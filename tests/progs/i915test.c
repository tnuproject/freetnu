/* i915's own requests, as Mesa makes them, on the simulated Tiger Lake of
 * tests/qemu/devices/dev-testxe.c (docs/testing.md): buffers, their two kinds
 * of mapping, batches on every engine, fences. Built for 64 and 32 bits. */
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

typedef uint32_t u32; typedef uint64_t u64;
struct getparam { int param; int *value; };
struct create { u64 size; u32 handle, pad; };
struct mmapoff { u32 handle, pad; u64 offset, flags, ext; };
struct domain { u32 handle, read, write; };
struct bowait { u32 handle, flags; int64_t timeout; };
struct object { u32 handle, nreloc; u64 relocs, align, offset, flags, rsvd1, rsvd2; };
struct reloc { u32 target, delta; u64 offset, presumed; u32 read, write; };
struct exec { u64 buffers; u32 count, start, len, dr1, dr4, ncliprects; u64 cliprects, flags, rsvd1, rsvd2; };
struct ctx { u32 id, pad; };
struct prime { u32 handle, flags; int fd; };
struct resets { u32 ctx, flags, count, active, pending, pad; };
struct userptr { u64 ptr, size; u32 flags, handle; };
#define IO(nr, t) _IOWR('d', 0x40 + (nr), t)
#define GETPARAM IO(0x06, struct getparam)
#define CREATE   IO(0x1b, struct create)
#define SETDOM   _IOW('d', 0x40 + 0x1f, struct domain)
#define EXEC2    _IOW('d', 0x40 + 0x29, struct exec)
#define EXEC2WR  IO(0x29, struct exec)
#define WAITBO   IO(0x2c, struct bowait)
#define CTXNEW   IO(0x2d, struct ctx)
#define CTXDEL   _IOW('d', 0x40 + 0x2e, struct ctx)
#define RESETS   IO(0x32, struct resets)
#define MMAPOFF  IO(0x24, struct mmapoff)
#define GEMCLOSE _IOW('d', 9, struct ctx)
#define TOFD     _IOWR('d', 0x2d, struct prime)
#define FROMFD   _IOWR('d', 0x2e, struct prime)
enum { PINNED = 1 << 4, WR = 1 << 2, B48 = 1 << 3 };
enum { NO_RELOC = 1 << 11, FENCE_OUT = 1 << 17, FENCE_IN = 1 << 16 };

static int fd, bad, all;
#define CHECK(x) do { all++; if (!(x)) { bad++; if (bad < 20) printf("i915test: line %d: %s (errno %d)\n", __LINE__, #x, errno); } } while (0)
static double now(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec * 1e3 + t.tv_nsec / 1e6; }

static u32 bo(u64 size) { struct create c = { size }; return ioctl(fd, CREATE, &c) ? 0 : c.handle; }
static void done(u32 h) { struct ctx c = { h }; ioctl(fd, GEMCLOSE, &c); }
/* kind: 1 write-combining, 2 cached */
static volatile u32 *map(u32 h, u64 size, int kind)
{
    struct mmapoff m = { .handle = h, .flags = kind };
    if (ioctl(fd, MMAPOFF, &m)) return NULL;
    void *p = mmap(NULL, size, PROT_READ | PROT_WRITE, MAP_SHARED, fd, m.offset);
    return p == MAP_FAILED ? NULL : p;
}
static int ready(u32 h, int64_t ns) { struct bowait w = { h, 0, ns }; return ioctl(fd, WAITBO, &w); }

/* one batch: the word v at address at, in object h, which is placed at base */
static int store_at(u32 ctx, int engine, u32 h, u64 base, u64 at, u32 v, u32 b, volatile u32 *bp, int in, int *out)
{
    static u32 slot;
    u32 *p = (u32 *)bp + 16 * (slot % 64), start = 64 * (slot % 64); slot++;
    p[0] = 0x20 << 23 | 2; p[1] = at; p[2] = at >> 32; p[3] = v; p[4] = 0xa << 23; p[5] = 0;
    __sync_synchronize();
    struct object o[2] = { { .handle = h, .offset = base, .flags = PINNED | WR | B48 }, { .handle = b, .offset = 0x7f0000000ull + ctx * 0x10000, .flags = PINNED | B48 } };
    struct exec e = { .buffers = (uintptr_t)o, .count = 2, .start = start, .len = 24, .flags = engine | NO_RELOC, .rsvd1 = ctx };
    if (in >= 0) { e.flags |= FENCE_IN; e.rsvd2 = in; }
    if (out) e.flags |= FENCE_OUT;
    int r = ioctl(fd, out ? EXEC2WR : EXEC2, &e);
    if (out) *out = r ? -1 : (int)(e.rsvd2 >> 32);
    return r;
}

static int store(u32 ctx, int engine, u32 h, u64 at, u32 v, u32 b, volatile u32 *bp, int in, int *out) { return store_at(ctx, engine, h, at & ~4095ull, at, v, b, bp, in, out); }

static void engines(void)
{
    u32 h = bo(8192), b = bo(4096); CHECK(h && b);
    volatile u32 *p = map(h, 8192, 1), *q = map(h, 8192, 2), *bp = map(b, 4096, 1);
    CHECK(p && q && bp);
    if (!p || !q || !bp) return;
    for (int i = 0; i < 2048; i++) CHECK(p[i] == 0);
    for (int e = 1; e <= 4; e++) for (int i = 0; i < 40; i++) {
        u32 v = e << 16 | i;
        CHECK(store(0, e, h, 0x100000000ull + 4 * (i + 100 * e), v, b, bp, -1, NULL) == 0);
        if (i % 8 == 7) { CHECK(ready(h, 2000000000) == 0); CHECK(p[i + 100 * e] == v); }
    }
    CHECK(ready(h, 2000000000) == 0);
    struct domain d = { h, 1, 0 }; CHECK(ioctl(fd, SETDOM, &d) == 0);
    for (int e = 1; e <= 4; e++) for (int i = 0; i < 40; i++) CHECK(q[i + 100 * e] == (u32)(e << 16 | i));
    munmap((void *)p, 8192); munmap((void *)q, 8192); munmap((void *)bp, 4096); done(h); done(b);
}

/* fences as a compositor uses them: wait in poll(2), chain two jobs */
static void fences(void)
{
    u32 h = bo(4096), b = bo(4096); volatile u32 *p = map(h, 4096, 1), *bp = map(b, 4096, 1);
    int f = -1, g = -1;
    CHECK(p && bp); if (!p || !bp) return;
    for (int i = 0; i < 50; i++) {
        CHECK(store(0, 1, h, 0x200000000ull, i, b, bp, -1, &f) == 0 && f >= 0);
        CHECK(store(0, 3, h, 0x200000004ull, i + 1, b, bp, f, &g) == 0 && g >= 0);
        struct pollfd w = { g, POLLIN, 0 };
        CHECK(poll(&w, 1, 2000) == 1 && (w.revents & POLLIN));
        CHECK(p[0] == (u32)i && p[1] == (u32)i + 1);
        close(f); close(g);
    }
    struct prime e = { .handle = h, .flags = O_CLOEXEC | O_RDWR }, m;
    CHECK(ioctl(fd, TOFD, &e) == 0 && e.fd >= 0);
    struct pollfd w = { e.fd, POLLIN | POLLOUT, 0 };
    CHECK(store(0, 1, h, 0x200000000ull, 77, b, bp, -1, NULL) == 0);
    w.events = POLLOUT; CHECK(poll(&w, 1, 2000) == 1 && p[0] == 77);
    volatile u32 *x = mmap(NULL, 4096, PROT_READ, MAP_SHARED, e.fd, 0);
    CHECK(x != MAP_FAILED && x[0] == 77 && x[1] == 50);
    int two = open("/dev/dri/renderD128", O_RDWR | O_CLOEXEC); m = (struct prime) { .fd = e.fd };
    CHECK(two >= 0 && ioctl(two, FROMFD, &m) == 0 && m.handle);
    close(two); close(e.fd);
}

/* many buffers of many sizes, each keeps what was put into it */
static void many(int seed)
{
    enum { N = 200 };
    static u32 h[N]; static volatile u32 *p[N]; static u64 size[N];
    struct ctx c = { 0 }; CHECK(ioctl(fd, CTXNEW, &c) == 0 && c.id);
    u32 b = bo(4096); volatile u32 *bp = map(b, 4096, 1); CHECK(bp != NULL); if (!bp) return;
    srand(seed);
    double t = now();
    for (int i = 0; i < N; i++) {
        size[i] = 4096ull * (1 + rand() % 200); h[i] = bo(size[i]); p[i] = map(h[i], size[i], 1 + (i & 1)); CHECK(p[i] != NULL); if (!p[i]) return;
        for (u64 k = 0; k < size[i] / 4; k += 256) p[i][k] = seed * 1000003 + i * 4099 + k;
        CHECK(store_at(c.id, 1 + 2 * (i & 1), h[i], 0x300000000ull + i * 0x100000ull, 0x300000000ull + i * 0x100000ull + size[i] - 4, i ^ 0x5a5a5a, b, bp, -1, NULL) == 0);
        if (i % 60 == 59) CHECK(ready(b, 2000000000) == 0);
        if (i >= 20 && rand() % 3 == 0) {       /* one goes while its job may still run */
            int j = rand() % (i - 10); if (h[j]) { munmap((void *)p[j], size[j]); done(h[j]); h[j] = 0; }
        }
    }
    for (int i = 0; i < N; i++) if (h[i]) {
        CHECK(ready(h[i], 2000000000) == 0);
        int wrong = 0;
        for (u64 k = 0; k < size[i] / 4; k += 256) wrong += p[i][k] != seed * 1000003 + i * 4099 + k;
        CHECK(wrong == 0); CHECK(p[i][size[i] / 4 - 1] == (u32)(i ^ 0x5a5a5a));
        munmap((void *)p[i], size[i]); done(h[i]);
    }
    CHECK(ioctl(fd, CTXDEL, &c) == 0);
    printf("i915test: %d buffers in %.0f ms\n", N, now() - t);
}

/* A batch that goes round until the word at its start becomes an end. `kind`: 0 other
 * work may come between, 1 nothing may (then only a reset gets the engine back) */
static int spin(u32 ctx, int engine, u32 b, volatile u32 *bp, int kind)
{
    u64 at = 0x500000000ull + ctx * 0x10000;
    bp[0] = kind ? 0x08 << 23 : 0x05 << 23;     /* MI_ARB_ON_OFF (off), MI_ARB_CHECK */
    bp[1] = 0x05 << 23; bp[2] = 0x31 << 23 | 1 << 8 | 1; bp[3] = at + 4; bp[4] = at >> 32; bp[5] = 0;
    __sync_synchronize();
    struct object o = { .handle = b, .offset = at, .flags = PINNED | B48 };
    struct exec e = { .buffers = (uintptr_t)&o, .count = 1, .len = 24, .flags = engine | NO_RELOC, .rsvd1 = ctx };
    return ioctl(fd, EXEC2, &e);
}
static void busy(int kind)
{
    static const char *const names[] = { "", "render", "video", "copy", "enhance" };
    for (int e = 1; e <= 4; e++) {
        struct ctx a = { 0 }, c = { 0 }; CHECK(ioctl(fd, CTXNEW, &a) == 0 && ioctl(fd, CTXNEW, &c) == 0);
        u32 s = bo(4096), h = bo(4096), b = bo(4096); volatile u32 *sp = map(s, 4096, 1), *p = map(h, 4096, 1), *bp = map(b, 4096, 1);
        CHECK(sp && p && bp); if (!sp || !p || !bp) return;
        CHECK(spin(a.id, e, s, sp, kind) == 0);
        CHECK(ready(s, 50000000) != 0);         /* it does not end by itself */
        double t = now();
        for (int i = 0; i < 20; i++) CHECK(store(c.id, e, h, 0x400000000ull + 4 * i, i + 1, b, bp, -1, NULL) == 0);
        CHECK(ready(h, 30000000000ll) == 0);
        for (int i = 0; i < 20; i++) CHECK(p[i] == (u32)i + 1);
        printf("i915test: %s engine: others' work was done after %.0f ms\n", names[e], now() - t);
        CHECK(now() - t < (kind ? 20000 : 1000));
        if (!kind) { sp[1] = 0x0a << 23; __sync_synchronize(); }
        CHECK(ready(s, 20000000000ll) == 0);
        struct resets r = { a.id }; CHECK(ioctl(fd, RESETS, &r) == 0 && !!r.active == kind);
        r = (struct resets) { c.id }; CHECK(ioctl(fd, RESETS, &r) == 0 && r.active == 0);
        ioctl(fd, CTXDEL, &a); ioctl(fd, CTXDEL, &c); munmap((void *)sp, 4096); munmap((void *)p, 4096); munmap((void *)bp, 4096); done(s); done(h); done(b);
    }
}
/* programs that are killed while the engine works for them */
static void killed(int kind)
{
    double t = now();
    for (int i = 0; i < 8; i++) {
        int go[2]; char x; CHECK(pipe(go) == 0);
        int pid = fork();
        if (pid == 0) {
            close(fd); fd = open("/dev/dri/renderD128", O_RDWR | O_CLOEXEC);
            struct ctx a = { 0 }; ioctl(fd, CTXNEW, &a);
            u32 s = bo(4096); volatile u32 *sp = map(s, 4096, 1);
            if (!sp || spin(a.id, 1 + i % 4, s, sp, kind)) _exit(1);
            if (write(go[1], "x", 1) != 1) _exit(1);
            ready(s, -1); _exit(1);             /* waits for ever */
        }
        close(go[1]); CHECK(read(go[0], &x, 1) == 1);
        usleep(20000); kill(pid, SIGKILL);
        int st; CHECK(waitpid(pid, &st, 0) == pid && WIFSIGNALED(st));
        close(go[0]);
    }
    printf("i915test: 8 programs killed in %.0f ms\n", now() - t);
    if (kind) {     /* what they left is found by the driver's heartbeat, and ended by resets */
        struct ctx c = { 0 }; CHECK(ioctl(fd, CTXNEW, &c) == 0);
        for (int e = 1; e <= 4; e++) {
            u32 h = bo(4096), b = bo(4096); volatile u32 *p = map(h, 4096, 1), *bp = map(b, 4096, 1);
            CHECK(p && bp && store(c.id, e, h, 0x400000000ull, 5, b, bp, -1, NULL) == 0 && ready(h, 40000000000ll) == 0 && p[0] == 5);
            munmap((void *)p, 4096); munmap((void *)bp, 4096); done(h); done(b);
        }
        ioctl(fd, CTXDEL, &c);
        printf("i915test: the engines were free after %.0f ms\n", now() - t);
    }
    engines(); fences();
}

int main(int argc, char **argv)
{
    int v = -1; struct getparam g = { 4, &v };
    fd = open("/dev/dri/renderD128", O_RDWR | O_CLOEXEC);
    if (fd < 0) { perror("renderD128"); return 1; }
    CHECK(ioctl(fd, GETPARAM, &g) == 0 && v == 0x9a49);
    if (argc > 1 && !strcmp(argv[1], "busy")) { busy(0); killed(0); }
    else if (argc > 1 && !strcmp(argv[1], "hang")) { busy(1); killed(1); }
    else { engines(); fences(); many(getpid()); }
    if (argc > 1 && atoi(argv[1]) > 0) {                             /* several programs at once */
        int n = atoi(argv[1]), s, k = 0;
        fflush(stdout);
        for (int i = 0; i < n; i++) if (fork() == 0) { close(fd); fd = open("/dev/dri/renderD128", O_RDWR | O_CLOEXEC); bad = all = 0; engines(); fences(); many(getpid()); _exit(bad != 0); }
        while (wait(&s) > 0) k += s == 0;
        CHECK(k == n); printf("i915test: %d of %d programs at once were right\n", k, n);
    }
    if (bad) printf("i915test: %d of %d checks FAILED\n", bad, all); else printf("i915test: %d bits, all %d checks passed\n", (int)sizeof(long) * 8, all);
    return bad != 0;
}
