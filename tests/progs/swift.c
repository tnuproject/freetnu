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

#include <sys/socket.h>
#include <sys/un.h>
#include <sys/uio.h>
#include <linux/futex.h>
#include <stddef.h>
#include <sys/timerfd.h>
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


// ---- local sockets: bytes and messages in both ways, with and without what
// goes the long way (descriptors, names, credentials)
static long lsend(int f, struct iovec *v, int n, int fd) {
    char c[CMSG_SPACE(4)] = { 0 };
    struct msghdr m = { .msg_iov = v, .msg_iovlen = n };
    if (fd >= 0) { m.msg_control = c; m.msg_controllen = sizeof c; struct cmsghdr *h = CMSG_FIRSTHDR(&m); h->cmsg_level = SOL_SOCKET; h->cmsg_type = SCM_RIGHTS; h->cmsg_len = CMSG_LEN(4); memcpy(CMSG_DATA(h), &fd, 4); }
    return sendmsg(f, &m, MSG_NOSIGNAL);
}
struct talk { int f; long n; int fds; };
static void *talks(void *x) {
    struct talk *t = x; static __thread unsigned char b[70000]; long at = 0; int k = 0;
    while (at < t->n) {
        int n = 1 + rnd() % (rnd() % 8 ? 300 : 69000); if (n > t->n - at) n = t->n - at;
        for (int i = 0; i < n; i++) b[i] = (at + i) * 7 >> 3;
        struct iovec v[3] = { { b, n / 3 }, { b + n / 3, 0 }, { b + n / 3, n - n / 3 } };
        long r; int how = rnd() % 4, fd = t->fds && k++ % 37 == 0;
        if (fd) r = lsend(t->f, v, 3, 1); else if (how == 0) r = write(t->f, b, n); else if (how == 1) r = send(t->f, b, n, MSG_NOSIGNAL); else if (how == 2) r = writev(t->f, v, 3); else r = lsend(t->f, v, 3, -1);
        if (r != n) { ok(0, "all of a write to a local socket"); printf("%ld of %d, way %d\n", r, n, how); break; }
        at += r;
    }
    shutdown(t->f, SHUT_WR); return (void *)at;
}
static void hears(int f, long want, int fds) {
    static unsigned char b[80000]; long at = 0; int got = 0;
    for (;;) {
        int n = 1 + rnd() % (rnd() % 8 ? 500 : 80000), how = rnd() % 4; long r; char c[CMSG_SPACE(16)];
        struct iovec v[2] = { { b, n / 2 }, { b + n / 2, n - n / 2 } };
        struct msghdr m = { .msg_iov = v, .msg_iovlen = 2, .msg_control = c, .msg_controllen = sizeof c, .msg_flags = 77 };
        if (fds) how = 3;
        if (how == 0) r = read(f, b, n); else if (how == 1) r = recv(f, b, n, 0); else if (how == 2) r = readv(f, v, 2); else {
            r = recvmsg(f, &m, 0);
            if (m.msg_flags) { ok(0, "flags of a message"); break; }
            for (struct cmsghdr *h = CMSG_FIRSTHDR(&m); r > 0 && h; h = CMSG_NXTHDR(&m, h)) { int d; memcpy(&d, CMSG_DATA(h), 4); got++; ok(fcntl(d, F_GETFD) == 0, "a descriptor that came"); close(d); }
        }
        if (r <= 0) { ok(r == 0, "end of a local socket"); break; }
        for (int i = 0; i < r; i++) if (b[i] != (unsigned char)((at + i) * 7 >> 3)) { ok(0, "bytes of a local socket"); return; }
        at += r;
    }
    ok(at == want, "how much came"); if (fds) ok(got > 0, "descriptors came");
}
static void sockets(double secs) {
    for (int fds = 0; fds < 2; fds++) for (int turn = 0; turn < 3; turn++) {
        int p[2]; ok(!socketpair(AF_UNIX, SOCK_STREAM, 0, p), "socketpair");
        struct talk t = { p[0], secs * 8000000, fds }; pthread_t th; pthread_create(&th, 0, talks, &t);
        hears(p[1], t.n, fds); pthread_join(th, 0); close(p[0]); close(p[1]);
    }
    char b[300] = "abcdefgh", c[300]; int p[2];
    // one large piece, taken whole though nobody reads yet
    signal(SIGPIPE, SIG_IGN);
    for (int type = 1; type < 6; type++) {
        if (type == 3 || type == 4) continue;
        ok(!socketpair(AF_UNIX, type, 0, p), "socketpair");
        ok(recv(p[0], c, 9, MSG_DONTWAIT) == -1 && errno == EAGAIN, "nothing there");
        ok(write(p[1], b, 8) == 8 && send(p[1], b, 3, 0) == 3, "two writes");
        struct pollfd q = { p[0], POLLIN | POLLOUT, 0 }; ok(poll(&q, 1, 0) == 1 && q.revents == (POLLIN | POLLOUT), "poll");
        ok(recv(p[0], c, 5, MSG_PEEK) == 5, "a look");
        if (type == SOCK_STREAM) ok(read(p[0], c, 300) == 11 && !memcmp(c, "abcdefghabc", 11), "both at once");
        else { ok(recv(p[0], c, 5, MSG_TRUNC) == 8, "its whole length"); ok(read(p[0], c, 300) == 3 && !memcmp(c, "abc", 3), "one by one"); }
        // names and flags
        struct sockaddr_un a; memset(&a, 9, sizeof a); struct iovec v = { c, 4 }; struct msghdr m = { .msg_name = &a, .msg_namelen = sizeof a, .msg_iov = &v, .msg_iovlen = 1, .msg_control = c + 100, .msg_controllen = 100, .msg_flags = 5 };
        write(p[1], b, 8); ok(recvmsg(p[0], &m, 0) == 4, "a message cut");
        ok(m.msg_flags == (type == SOCK_STREAM ? 0 : MSG_TRUNC) && m.msg_controllen == 0, "what is said of it"); if (type != SOCK_DGRAM) ok(m.msg_namelen == 0, "no name");
        if (type == SOCK_STREAM) read(p[0], c, 300);
        // who sent it
        int one = 1; setsockopt(p[0], SOL_SOCKET, SO_PASSCRED, &one, 4); write(p[1], b, 8);
        m.msg_controllen = 100; ok(recvmsg(p[0], &m, 0) == 4 && m.msg_controllen >= CMSG_LEN(12), "with credentials");
        if (m.msg_controllen >= CMSG_LEN(12)) { struct cmsghdr *h = CMSG_FIRSTHDR(&m); struct { int pid, uid, gid; } u; memcpy(&u, CMSG_DATA(h), 12); ok(u.pid == getpid() && u.uid == (int)getuid() && u.gid == (int)getgid(), "whose"); }
        one = 0; setsockopt(p[0], SOL_SOCKET, SO_PASSCRED, &one, 4); recv(p[0], c, 300, MSG_DONTWAIT);
        // full
        fcntl(p[1], F_SETFL, O_NONBLOCK); long n = 0, r; while ((r = write(p[1], b, 300)) > 0) n += r; ok(r == -1 && errno == EAGAIN && n > 50000, "full");
        q = (struct pollfd){ p[1], POLLOUT, 0 }; ok(poll(&q, 1, 0) == 0, "no room"); long g = 0; while ((r = recv(p[0], c, 300, MSG_DONTWAIT)) > 0) g += r; ok(g == n, "all of it back"); ok(poll(&q, 1, 0) == 1, "room again");
        // the end
        write(p[1], b, 8); close(p[1]); ok(read(p[0], c, 300) == 8, "what was sent before the end");
        if (type != SOCK_DGRAM) { ok(read(p[0], c, 300) == 0 && read(p[0], c, 300) == 0, "the end"); ok(write(p[0], b, 1) == -1 && errno == EPIPE, "nobody hears"); }
        else ok(write(p[0], b, 1) == -1 && errno == ECONNREFUSED, "nobody hears");
        close(p[0]);
    }
}
static void *answers(void *x) { int f = (int)(long)x; char b[64]; long r; while ((r = read(f, b, 64)) > 0) if (write(f, b, r) != r) break; return 0; }
static void echo(int rounds) {
    int p[2]; socketpair(AF_UNIX, SOCK_STREAM, 0, p); pthread_t t; pthread_create(&t, 0, answers, (void *)(long)p[1]);
    char b[64]; double a = now(); int i;
    for (i = 0; i < rounds; i++) { int v = i, w = -1; if (write(p[0], &v, 4) != 4 || read(p[0], b, 64) != 4) break; memcpy(&w, b, 4); if (w != i) break; }
    ok(i == rounds, "an echo"); printf("echo %.0f ns\n", (now() - a) * 1e9 / rounds); close(p[0]); shutdown(p[1], SHUT_RDWR); pthread_join(t, 0); close(p[1]);
}

// ---- futex: a lock by hand, a ball that goes round; no wake-up may be lost
static long strange, told_strange;
static int fx(int *a, int op, int v, struct timespec *t, int bits) {
    int r = syscall(SYS_futex, a, op, v, t, 0, bits);
    // (what the C library takes for an error of the kernel, and ends)
    if ((op & 127) == FUTEX_WAIT && !t && (r > 0 || r < 0 && errno != EAGAIN && errno != EINTR)) { __sync_fetch_and_add(&strange, 1); told_strange = r > 0 ? r : -errno; }
    return r;
}
static int lockword, ball, howmany; static long held; static volatile int rounds_left; static int flag_private;
static void take(void) { int c = 0; if (__atomic_compare_exchange_n(&lockword, &c, 1, 0, 5, 5)) return; while (__atomic_exchange_n(&lockword, 2, 5)) { struct timespec t = { 20, 0 }; if (fx(&lockword, FUTEX_WAIT | flag_private, 2, &t, 0) < 0 && errno == ETIMEDOUT) { ok(0, "a wake-up of the lock"); return; } } }
static void give(void) { if (__atomic_exchange_n(&lockword, 0, 5) == 2) fx(&lockword, FUTEX_WAKE | flag_private, 1, 0, 0); }
static void *locks(void *x) { for (long i = 0; i < (long)x; i++) { take(); held++; give(); } return 0; }
static void *plays(void *x) {
    int me = (int)(long)x;
    for (;;) {
        int b = __atomic_load_n(&ball, 5); if (b < 0) return 0;
        if (b % howmany == me) { __atomic_store_n(&ball, rounds_left-- > 0 ? b + 1 : -1, 5); fx(&ball, FUTEX_WAKE_BITSET | flag_private, 1 << 30, 0, me & 1 ? -1 : 0xffff); continue; }
        struct timespec t = { 20, 0 }; int r = me & 1 ? fx(&ball, FUTEX_WAIT | flag_private, b, &t, 0) : fx(&ball, FUTEX_WAIT_BITSET | flag_private, b, 0, 1 << (me & 15));
        if (r < 0 && errno == ETIMEDOUT) { ok(0, "a wake-up of the ball"); __atomic_store_n(&ball, -1, 5); fx(&ball, FUTEX_WAKE | flag_private, 99, 0, 0); return 0; }
    }
}
static void futexes(double secs) {
    int w = 5; ok(fx(&w, FUTEX_WAKE, 1, 0, 0) == 0, "nobody waits"); ok(fx(&w, FUTEX_WAIT, 4, 0, 0) == -1 && errno == EAGAIN, "not that value");
    ok(fx(&w, FUTEX_WAIT_BITSET, 5, 0, 0) == -1 && errno == EINVAL, "no bits"); ok(syscall(SYS_futex, 8, FUTEX_WAKE, 1, 0, 0, 0) == -1 && errno == EFAULT, "no memory");
    ok(syscall(SYS_futex, (char *)&w + 1, FUTEX_WAKE, 1, 0, 0, 0) == -1 && errno == EINVAL, "not at a word");
    for (int f = 0; f < 2; f++) {
        flag_private = f ? 128 : 0; pthread_t t[6]; double a = now(); long n = secs * 60000;
        held = 0; lockword = 0; for (int i = 0; i < 6; i++) pthread_create(&t[i], 0, locks, (void *)n); for (int i = 0; i < 6; i++) pthread_join(t[i], 0);
        ok(held == 6 * n, "a lock of six"); double l = now() - a; a = now();
        for (howmany = 2; howmany < 6; howmany++) { ball = 0; rounds_left = secs * 4000; for (long i = 0; i < howmany; i++) pthread_create(&t[i], 0, plays, (void *)i); for (int i = 0; i < howmany; i++) pthread_join(t[i], 0); }
        printf("futex%s: lock %.0f ns, ball %.0f ns\n", f ? " private" : "", l * 1e9 / (6 * n), (now() - a) * 1e9 / (secs * 16000)); fflush(stdout);
    }
    // between programs
    int *s = mmap(0, 4096, 3, MAP_SHARED | MAP_ANONYMOUS, -1, 0); int n = secs * 6000; pid_t c = fork();
    if (!c) { for (int i = 0; i < n; i++) { while (__atomic_load_n(s, 5) != 2 * i + 1) fx(s, FUTEX_WAIT, 2 * i, 0, 0); __atomic_store_n(s, 2 * i + 2, 5); fx(s, FUTEX_WAKE, 1, 0, 0); } _exit(0); }
    double a = now(); int bad = 0;
    for (int i = 0; i < n && !bad; i++) { __atomic_store_n(s, 2 * i + 1, 5); fx(s, FUTEX_WAKE, 1, 0, 0); while (__atomic_load_n(s, 5) != 2 * i + 2) { struct timespec t = { 20, 0 }; if (fx(s, FUTEX_WAIT, 2 * i + 1, &t, 0) < 0 && errno == ETIMEDOUT) { bad = 1; break; } } }
    ok(!bad, "a wake-up between programs"); if (bad) kill(c, 9); waitpid(c, 0, 0); printf("futex shared: %.0f ns\n", (now() - a) * 1e9 / n);
    ok(!strange, "what a wait for a word returns"); if (strange) printf("strange: %ld times, %ld\n", strange, told_strange);
}


// ---- epoll and poll: what they say, against the same question asked the long
// way (with a signal mask); then bytes from many to one, none may be lost
#define N 14
static int rd[N], wr[N]; static uint32_t how[N];
static int slowly(int f, int ev) { struct pollfd p = { f, ev, 0 }; struct timespec z = { 0, 0 }; sigset_t m; sigprocmask(0, 0, &m); int r = ppoll(&p, 1, &z, &m); return r > 0 ? p.revents : 0; }
static int cmpev(const void *a, const void *b) { return ((struct epoll_event *)a)->data.fd - ((struct epoll_event *)b)->data.fd; }
static void makes(int i) {
    int p[2];
    switch (i % 5) {
        case 0: pipe2(p, O_NONBLOCK); rd[i] = p[0]; wr[i] = p[1]; break;
        case 1: rd[i] = wr[i] = eventfd(0, EFD_NONBLOCK); break;
        case 2: socketpair(AF_UNIX, SOCK_STREAM | SOCK_NONBLOCK, 0, p); rd[i] = p[0]; wr[i] = p[1]; break;
        case 3: socketpair(AF_UNIX, SOCK_DGRAM | SOCK_NONBLOCK, 0, p); rd[i] = p[0]; wr[i] = p[1]; break;
        case 4: rd[i] = timerfd_create(CLOCK_MONOTONIC, TFD_NONBLOCK); wr[i] = -1; break;
    }
}
static void ends_of(int i) { close(rd[i]); if (wr[i] >= 0 && wr[i] != rd[i]) close(wr[i]); }
static void waits(double secs) {
    int a = epoll_create1(0), b = epoll_create1(0), l = epoll_create1(0); long steps = 0, told = 0; double t0 = now();
    for (int i = 0; i < N; i++) {
        makes(i); how[i] = (EPOLLIN | (i & 1 ? EPOLLOUT : 0) | (i % 3 == 0 ? EPOLLRDHUP : 0)) | EPOLLET;
        struct epoll_event e = { how[i], { .fd = i } }; epoll_ctl(a, EPOLL_CTL_ADD, rd[i], &e); epoll_ctl(b, EPOLL_CTL_ADD, rd[i], &e);
        e.events &= ~EPOLLET; epoll_ctl(l, EPOLL_CTL_ADD, rd[i], &e);
    }
    sigset_t m; sigprocmask(0, 0, &m); char buf[4096];
    while (now() - t0 < secs * 2 && !wrong) {
        for (int k = rnd() % 4; k >= 0; k--) {
            int i = rnd() % N; uint64_t one = 1;
            switch (rnd() % 7) {
                case 0: case 1: if (wr[i] >= 0) write(wr[i], &one, 8); else { struct itimerspec t = { { 0, rnd() % 3 ? 0 : 300000 }, { 0, 1 + rnd() % 500000 } }; timerfd_settime(rd[i], 0, &t, 0); } break;
                case 2: case 3: read(rd[i], buf, 8); break;
                case 4: while (read(rd[i], buf, 4096) > 0) if (i % 5 == 4) break; break;
                case 5: if (i % 5 != 1 && wr[i] >= 0 && rnd() % 4 == 0) { if (i % 5 == 0) for (int n = 0; n < 20 && write(wr[i], buf, 4096) > 0; n++); else for (int n = 0; n < 90 && write(rd[i], buf, 4096) > 0; n++); } break;
                case 6: if (rnd() % 20 == 0) { // another file, perhaps by the same number
                    ends_of(i); makes(i); struct epoll_event e = { how[i], { .fd = i } }; ok(!epoll_ctl(a, EPOLL_CTL_ADD, rd[i], &e) && !epoll_ctl(b, EPOLL_CTL_ADD, rd[i], &e), "a new file in the set"); e.events &= ~EPOLLET; epoll_ctl(l, EPOLL_CTL_ADD, rd[i], &e); }
                    else if (rnd() % 8 == 0 && i % 5 == 2) shutdown(wr[i], SHUT_WR); break;
            }
        }
        struct epoll_event x[N], y[N]; memset(x, 0, sizeof x); memset(y, 0, sizeof y);
        // (a timer may run out between two questions: those are asked again)
        int was[N], is[N]; for (int i = 0; i < N; i++) was[i] = slowly(rd[i], how[i] & 0x201f);
        int nl = epoll_wait(l, y, N, 0); struct pollfd p[N]; for (int i = 0; i < N; i++) p[i] = (struct pollfd){ rd[i], how[i] & 0x201f, 0x7777 }; int np = poll(p, N, 0);
        for (int i = 0; i < N; i++) is[i] = slowly(rd[i], how[i] & 0x201f);
        int calm = !memcmp(was, is, sizeof was), n = 0; for (int i = 0; i < N; i++) n += is[i] != 0;
        if (calm) {
            ok(nl == n, "how many are ready"); ok(np == n, "how many poll says"); qsort(y, nl > 0 ? nl : 0, sizeof *y, cmpev);
            for (int i = 0, k = 0; i < N; i++) { ok(p[i].revents == is[i], "what poll says of one"); if (is[i]) { ok(k < nl && y[k].data.fd == i && (int)y[k].events == is[i], "what epoll says of one"); k++; } }
        }
        if (wrong) { printf("ready %d, epoll %d, poll %d\n", n, nl, np); for (int i = 0; i < N; i++) printf(" %d(%d):%x/%x", i, i % 5, is[i], p[i].revents); printf("\n"); break; }
        int na = epoll_wait(a, x, N, 0), nb = epoll_pwait(b, y, N, 0, &m); qsort(x, na, sizeof *x, cmpev); qsort(y, nb, sizeof *y, cmpev);
        for (int i = 0, j = 0; i < na || j < nb;) {
            if (i < na && j < nb && x[i].data.fd == y[j].data.fd) { if (x[i].data.fd % 5 != 4 && x[i].events != y[j].events) { ok(0, "an edge, two ways"); printf("%d: %x %x\n", x[i].data.fd, x[i].events, y[j].events); } i++; j++; continue; }
            int f = j >= nb || i < na && x[i].data.fd < y[j].data.fd ? x[i++].data.fd : y[j++].data.fd;
            if (f % 5 != 4) { ok(0, "an edge told by one of two"); printf("%d of kind %d\n", f, f % 5); }
        }
        steps++; told += na;
    }
    printf("epoll: %ld steps, %ld edges\n", steps, told); for (int i = 0; i < N; i++) ends_of(i); close(a); close(b); close(l);
}
static long sent[8]; static volatile int gone;
static void *sends(void *x) { int i = (int)(long)x; uint64_t one = 1; long n = 0; while (!stop) { if (write(wr[i], &one, 8) == 8) n++; else sched_yield(); if (rnd() % 64 == 0) { struct timespec t = { 0, rnd() % 200000 }; nanosleep(&t, 0); } } sent[i] = n; __atomic_add_fetch(&gone, 1, 5); int k = eventfd(0, 0); close(k); return 0; }
static void many(double secs, uint32_t flags) {
    int e = epoll_create1(0), last = eventfd(0, EFD_NONBLOCK); pthread_t t[8]; long got[8] = { 0 }, waits = 0; stop = 0; gone = 0;
    for (int i = 0; i < 4; i++) { makes(i); struct epoll_event v = { EPOLLIN | flags, { .fd = i } }; epoll_ctl(e, EPOLL_CTL_ADD, rd[i], &v); }
    struct epoll_event v = { EPOLLIN, { .fd = 99 } }; epoll_ctl(e, EPOLL_CTL_ADD, last, &v);
    for (int i = 0; i < 4; i++) pthread_create(&t[i], 0, sends, (void *)(long)i);
    double end = now() + secs; int over = 0;
    while (!over) {
        if (now() > end && !stop) { stop = 1; for (int i = 0; i < 4; i++) pthread_join(t[i], 0); uint64_t one = 1; write(last, &one, 8); }
        struct epoll_event x[8]; int n = epoll_wait(e, x, 8, 20000); waits++; if (n <= 0) { ok(0, "a wake-up of epoll"); break; }
        for (int k = 0; k < n; k++) {
            int i = x[k].data.fd; if (i == 99) { over = n == 1; continue; }
            uint64_t b[64]; long r; while ((r = read(rd[i], b, sizeof b)) > 0) { got[i] += i == 1 ? (long)b[0] : r / 8; if (!(flags & EPOLLET)) break; }
            if (flags & EPOLLONESHOT) { struct epoll_event v = { EPOLLIN | flags, { .fd = i } }; epoll_ctl(e, EPOLL_CTL_MOD, rd[i], &v); }
        }
    }
    for (int i = 0; i < 4; i++) { if (got[i] != sent[i]) { ok(0, "all that was sent"); printf("%d: %ld of %ld\n", i, got[i], sent[i]); } ends_of(i); }
    printf("epoll %x: %ld %ld %ld %ld in %ld waits\n", flags, got[0], got[1], got[2], got[3], waits); fflush(stdout); close(e); close(last);
}


// ---- pages given to several at once: what each wrote is there, whoever got
// the page; also while they are taken away, protected, copied by fork
#define PG 256
static unsigned char *land; static pthread_barrier_t gate; static int mapfd, sort;
static void *steps(void *x) {
    int me = (int)(long)x;
    for (;;) {
        pthread_barrier_wait(&gate); if (stop) return 0;
        for (int i = 0; i < PG; i++) { int k = me & 1 ? PG - 1 - i : i; volatile int *w = (int *)(land + k * 4096L) + 16 + me; if (sort == 2 && !(me & 2)) { ok(((unsigned char *)land)[k * 4096L + 8] == (unsigned char)k, "a page of a file"); } *w = me * 1000 + k; }
        pthread_barrier_wait(&gate);
    }
}
static void pages(double secs) {
    char b[4096]; mapfd = open("/tmp/swift-m", O_RDWR | O_CREAT | O_TRUNC, 0600); for (int i = 0; i < PG; i++) { memset(b, i, sizeof b); write(mapfd, b, 4096); }
    pthread_t t[4]; stop = 0; pthread_barrier_init(&gate, 0, 5); for (long i = 0; i < 4; i++) pthread_create(&t[i], 0, steps, (void *)i);
    double end = now() + secs; long n = 0;
    while (now() < end) {
        sort = n % 4; land = mmap(0, PG * 4096L, 3, sort == 0 || sort == 3 ? MAP_PRIVATE | MAP_ANONYMOUS : sort == 1 ? MAP_SHARED | MAP_ANONYMOUS : MAP_PRIVATE, sort == 2 ? mapfd : -1, 0);
        if (land == MAP_FAILED) { ok(0, "mmap"); break; }
        pthread_barrier_wait(&gate);
        if (sort == 3) { pid_t c = fork(); if (!c) { for (int k = 0; k < PG; k++) for (int m = 0; m < 4; m++) { int w = ((int *)(land + k * 4096L))[16 + m]; if (w && w != m * 1000 + k) _exit(1); } _exit(0); } int st; waitpid(c, &st, 0); ok(st == 0, "what a child sees"); }
        pthread_barrier_wait(&gate);
        for (int k = 0; k < PG; k++) for (int m = 0; m < 4; m++) if (((int *)(land + k * 4096L))[16 + m] != m * 1000 + k) { ok(0, "what was written into a new page"); printf("sort %d page %d of %d\n", sort, k, m); k = PG; break; }
        if (sort == 2) for (int k = 0; k < PG; k++) if (land[k * 4096L + 4000] != (unsigned char)k) { ok(0, "the rest of a page of a file"); break; }
        munmap(land, PG * 4096L); n++;
    }
    // taken away and given again, all the time: zeros or what was written, never anything else
    land = mmap(0, PG * 4096L, 3, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0); sort = 0; long m = 0; end = now() + secs / 2;
    while (now() < end) {
        pthread_barrier_wait(&gate);
        for (int k = 0; k < 6; k++) { int a = rnd() % (PG - 32), l = 1 + rnd() % 32; if (k & 1) madvise(land + a * 4096L, l * 4096L, MADV_DONTNEED); else { mprotect(land + a * 4096L, l * 4096L, PROT_READ | PROT_WRITE | PROT_EXEC); mprotect(land + a * 4096L, l * 4096L, PROT_READ | PROT_WRITE); } }
        pthread_barrier_wait(&gate); m++;
        for (int k = 0; k < PG; k++) for (int j = 0; j < 1024; j++) { int w = ((int *)(land + k * 4096L))[j]; if (w && !(j >= 16 && j < 20 && w == (j - 16) * 1000 + k)) { ok(0, "something strange in a page"); k = PG; break; } }
    }
    stop = 1; pthread_barrier_wait(&gate); for (int i = 0; i < 4; i++) pthread_join(t[i], 0); munmap(land, PG * 4096L);
    // no right, no page
    unsigned char *r = mmap(0, 4096, PROT_READ, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0); pid_t c = fork(); if (!c) { signal(SIGSEGV, SIG_DFL); r[0] = 1; _exit(0); } int st; waitpid(c, &st, 0); ok(WIFSIGNALED(st) && WTERMSIG(st) == SIGSEGV, "a write where only reading is allowed");
    r = mmap(0, 8 * 4096, 3, MAP_SHARED, mapfd, PG * 4096L); c = fork(); if (!c) { signal(SIGBUS, SIG_DFL); r[4096] = 1; _exit(0); } waitpid(c, &st, 0); ok(WIFSIGNALED(st) && WTERMSIG(st) == SIGBUS, "a page behind the end of a file");
    close(mapfd); printf("pages: %ld and %ld rounds\n", n, m);
}

int main(int n, char **v) {
    double secs = n > 1 ? atof(v[1]) : 1; int rounds = secs * 2000;
    // (swift 0.2 many 500: only the waits of many, so often)
    if (n > 3 && !strcmp(v[2], "many")) { for (int i = atoi(v[3]); i > 0 && !wrong; i--) for (int k = 0; k < 4; k++) many(secs, (k & 1 ? EPOLLET : 0) | (k & 2 ? EPOLLONESHOT : 0)); printf("swift: %d wrong\n", wrong); return wrong != 0; }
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
    futexes(secs); printf("futexes\n"); fflush(stdout);
    sockets(secs); printf("sockets\n"); fflush(stdout); echo(secs * 4000);
    pages(secs * 2); fflush(stdout);
    waits(secs); many(secs, 0); many(secs, EPOLLET); many(secs, EPOLLET | EPOLLONESHOT); many(secs, EPOLLONESHOT);
    printf("swift: %d wrong\n", wrong);
    return wrong != 0;
}
