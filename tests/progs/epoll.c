/* Regression test of epoll (kernel/src/fs/epoll.rs): level, edge-triggered
 * and one-shot items, closed descriptors, nesting, mount-table events. The
 * same program passes on Linux; run it as root (the mount case is skipped
 * otherwise).   usage: epoll [NAME] */
#define _GNU_SOURCE
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <netinet/in.h>
#include <poll.h>
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/epoll.h>
#include <sys/eventfd.h>
#include <sys/inotify.h>
#include <sys/mount.h>
#include <sys/select.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/timerfd.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#define CHECK(c) do { if (!(c)) { printf("  line %d: %s (errno %d)\n", __LINE__, #c, errno); fflush(stdout); _exit(1); } } while (0)

static struct epoll_event ev[8];
static int add(int ep, int fd, uint32_t e) { struct epoll_event x = { .events = e, .data.fd = fd }; return epoll_ctl(ep, EPOLL_CTL_ADD, fd, &x); }
static int mod(int ep, int fd, uint32_t e) { struct epoll_event x = { .events = e, .data.fd = fd }; return epoll_ctl(ep, EPOLL_CTL_MOD, fd, &x); }
static int now(int ep) { return epoll_wait(ep, ev, 8, 0); }
static double secs(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec + t.tv_nsec / 1e9; }
static void ms(int n) { struct timespec t = { n / 1000, n % 1000 * 1000000L }; nanosleep(&t, 0); }

static void level(void) {
    int ep = epoll_create1(0), p[2]; char b[8];
    CHECK(!pipe2(p, O_NONBLOCK) && !add(ep, p[0], EPOLLIN));
    CHECK(now(ep) == 0);
    CHECK(write(p[1], "ab", 2) == 2);
    CHECK(now(ep) == 1 && now(ep) == 1 && ev[0].events == EPOLLIN && ev[0].data.fd == p[0]);
    CHECK(read(p[0], b, 8) == 2 && now(ep) == 0);
    close(p[1]);
    CHECK(now(ep) == 1 && ev[0].events & EPOLLHUP);
}

static void edge_pipe(void) {
    int ep = epoll_create1(0), p[2]; char b[8];
    CHECK(!pipe2(p, O_NONBLOCK) && !add(ep, p[0], EPOLLIN | EPOLLET));
    for (int i = 0; i < 50; i++) {
        CHECK(write(p[1], "ab", 2) == 2);
        CHECK(now(ep) == 1 && now(ep) == 0);
        CHECK(write(p[1], "c", 1) == 1);           /* more data, none read */
        CHECK(now(ep) == 1 && now(ep) == 0);
        if (i & 1) CHECK(read(p[0], b, 8) == 3);   /* short read, no EAGAIN */
        else { CHECK(read(p[0], b, 3) == 3); CHECK(read(p[0], b, 8) == -1 && errno == EAGAIN); }
        CHECK(now(ep) == 0);
    }
    close(p[1]);
    CHECK(now(ep) == 1 && ev[0].events & EPOLLHUP && now(ep) == 0);
    CHECK(read(p[0], b, 8) == 0 && now(ep) == 0);  /* end of file is told once */
}

static void edge_eventfd(void) {
    int ep = epoll_create1(0), e = eventfd(0, EFD_NONBLOCK); uint64_t v = 1;
    CHECK(!add(ep, e, EPOLLIN | EPOLLET) && now(ep) == 0);
    for (int i = 0; i < 20; i++) { CHECK(write(e, &v, 8) == 8); CHECK(now(ep) == 1 && now(ep) == 0); } /* never read: mio, tokio */
    CHECK(read(e, &v, 8) == 8 && v == 20 && now(ep) == 0);
}

static void edge_timer(void) {
    int ep = epoll_create1(0), t = timerfd_create(CLOCK_MONOTONIC, TFD_NONBLOCK);
    struct itimerspec it = { { 0, 20000000 }, { 0, 20000000 } };
    CHECK(!add(ep, t, EPOLLIN | EPOLLET) && !timerfd_settime(t, 0, &it, 0));
    double s = secs();
    for (int i = 0; i < 5; i++) CHECK(epoll_wait(ep, ev, 8, 2000) == 1);  /* unread, periodic */
    CHECK(secs() - s > 0.07);
}

static void edge_socket(void) {
    int ep = epoll_create1(0), s[2]; static char b[65536]; long n = 0, k;
    CHECK(!socketpair(AF_UNIX, SOCK_STREAM | SOCK_NONBLOCK, 0, s));
    CHECK(!add(ep, s[0], EPOLLIN | EPOLLOUT | EPOLLRDHUP | EPOLLET));
    CHECK(now(ep) == 1 && ev[0].events == EPOLLOUT && now(ep) == 0);
    CHECK(write(s[0], "x", 1) == 1 && now(ep) == 0);   /* room left: no new event */
    CHECK(write(s[1], "x", 1) == 1);
    CHECK(now(ep) == 1 && ev[0].events == (EPOLLIN | EPOLLOUT) && now(ep) == 0);
    CHECK(read(s[0], b, 9) == 1 && read(s[0], b, 9) == -1 && now(ep) == 0);
    while ((k = write(s[0], b, sizeof b)) > 0) n += k;
    CHECK(errno == EAGAIN && n > 0 && now(ep) == 0);
    while (read(s[1], b, sizeof b) > 0) ;
    CHECK(now(ep) == 1 && ev[0].events == EPOLLOUT && now(ep) == 0);
    /* half-closed: the peer sends no more, but still listens */
    CHECK(!shutdown(s[1], SHUT_WR));
    CHECK(now(ep) == 1 && ev[0].events == (EPOLLIN | EPOLLOUT | EPOLLRDHUP) && now(ep) == 0);
    CHECK(read(s[0], b, 9) == 0 && write(s[0], "bye", 3) == 3 && read(s[1], b, 9) == 3);
    close(s[1]);
    CHECK(now(ep) == 1 && ev[0].events & EPOLLHUP);
}

static void edge_tcp(void) {
    int ep = epoll_create1(0), l = socket(AF_INET, SOCK_STREAM | SOCK_NONBLOCK, 0), one = 1; char b[8];
    struct sockaddr_in a = { .sin_family = AF_INET, .sin_addr.s_addr = htonl(INADDR_LOOPBACK) }; socklen_t al = sizeof a;
    setsockopt(l, SOL_SOCKET, SO_REUSEADDR, &one, sizeof one);
    CHECK(!bind(l, (void *)&a, sizeof a) && !getsockname(l, (void *)&a, &al) && !listen(l, 8));
    CHECK(!add(ep, l, EPOLLIN | EPOLLET) && now(ep) == 0);
    for (int i = 0; i < 10; i++) {
        int ce = epoll_create1(0), c = socket(AF_INET, SOCK_STREAM | SOCK_NONBLOCK, 0), r, s;
        r = connect(c, (void *)&a, sizeof a); CHECK(r == 0 || errno == EINPROGRESS);
        CHECK(!add(ce, c, EPOLLIN | EPOLLOUT | EPOLLET));
        CHECK(epoll_wait(ce, ev, 8, 2000) == 1 && ev[0].events == EPOLLOUT);
        CHECK(epoll_wait(ep, ev, 8, 2000) == 1);
        s = accept4(l, 0, 0, SOCK_NONBLOCK); CHECK(s >= 0);
        CHECK(accept4(l, 0, 0, SOCK_NONBLOCK) == -1 && errno == EAGAIN);
        for (int j = 0; j < 5; j++) {
            CHECK(write(s, "hi", 2) == 2);
            CHECK(epoll_wait(ce, ev, 8, 2000) == 1 && ev[0].events & EPOLLIN && read(c, b, 8) == 2 && now(ce) == 0);
        }
        close(s);
        CHECK(epoll_wait(ce, ev, 8, 2000) == 1 && ev[0].events & EPOLLIN && read(c, b, 8) == 0);
        close(c); close(ce);
    }
}

static void mountinfo(void) {
    int ep = epoll_create1(0), top = epoll_create1(0), m = open("/proc/self/mountinfo", O_RDONLY | O_CLOEXEC), n = 0;
    if (m < 0) m = open("/proc/self/mounts", O_RDONLY | O_CLOEXEC);
    CHECK(m >= 0 && !add(ep, m, EPOLLIN | EPOLLET) && !add(top, ep, EPOLLIN));
    while (now(ep) > 0) CHECK(++n < 10);     /* libmount's mnt_monitor drains it like this */
    CHECK(now(top) == 0);
    struct pollfd p = { m, POLLPRI, 0 };
    CHECK(poll(&p, 1, 0) == 0);
    if (geteuid()) { puts("  (not root: mount events skipped)"); return; }
    mkdir("/tmp/epoll-mnt", 0755);
    CHECK(!mount("none", "/tmp/epoll-mnt", "tmpfs", 0, 0));
    CHECK(now(top) == 1 && now(ep) == 1 && now(ep) == 0 && now(top) == 0);
    CHECK(!umount("/tmp/epoll-mnt"));
    CHECK(poll(&p, 1, 1000) == 1 && p.revents & POLLPRI);
    CHECK(poll(&p, 1, 0) == 0);
    rmdir("/tmp/epoll-mnt");
}

static void closed(void) {
    int ep = epoll_create1(0), p[2], d;
    CHECK(!pipe(p) && !add(ep, p[1], EPOLLOUT) && now(ep) == 1);
    d = p[1]; close(p[1]);                   /* leaves the set ... */
    struct pollfd h = { p[0], POLLIN, 0 };
    CHECK(now(ep) == 0 && poll(&h, 1, 0) == 1 && h.revents & POLLHUP);  /* ... and really closes */
    int e = eventfd(1, 0);
    CHECK(dup2(e, d) == d && !add(ep, d, EPOLLIN) && now(ep) == 1);     /* number reused */
    CHECK(add(ep, d, EPOLLIN) == -1 && errno == EEXIST);
    CHECK(!epoll_ctl(ep, EPOLL_CTL_DEL, d, 0) && now(ep) == 0);
    CHECK(epoll_ctl(ep, EPOLL_CTL_DEL, d, 0) == -1 && errno == ENOENT);
}

static void nested(void) {
    int a = epoll_create1(0), b = epoll_create1(0), e = eventfd(0, EFD_NONBLOCK); uint64_t v = 1;
    CHECK(!add(a, e, EPOLLIN) && !add(b, a, EPOLLIN) && now(b) == 0);
    CHECK(write(e, &v, 8) == 8 && now(b) == 1 && now(a) == 1);
    CHECK(read(e, &v, 8) == 8 && now(b) == 0);
    CHECK(add(a, b, EPOLLIN) == -1 && errno == ELOOP);
    CHECK(add(a, a, EPOLLIN) == -1 && errno == EINVAL);
    int f = open("/tmp/epoll-file", O_CREAT | O_RDWR, 0600);
    CHECK(f >= 0 && add(a, f, EPOLLIN) == -1 && errno == EPERM);
    unlink("/tmp/epoll-file");
}

static void oneshot(void) {
    int ep = epoll_create1(0), e = eventfd(1, 0);
    CHECK(!add(ep, e, EPOLLIN | EPOLLONESHOT) && now(ep) == 1 && now(ep) == 0);
    CHECK(!mod(ep, e, EPOLLIN | EPOLLONESHOT) && now(ep) == 1 && now(ep) == 0);
    CHECK(!mod(ep, e, EPOLLIN | EPOLLET) && now(ep) == 1 && now(ep) == 0);
    CHECK(!mod(ep, e, EPOLLIN | EPOLLET) && now(ep) == 1 && now(ep) == 0);
}

static int tep, tfd;
static void *later(void *x) { (void)x; ms(50); add(tep, tfd, EPOLLIN); return 0; }
static void added_while_waiting(void) {
    pthread_t t; tep = epoll_create1(0); tfd = eventfd(1, 0);
    CHECK(!pthread_create(&t, 0, later, 0));
    double s = secs();
    CHECK(epoll_wait(tep, ev, 8, 3000) == 1 && secs() - s < 2);
    pthread_join(t, 0);
}

static void fair(void) {
    int ep = epoll_create1(0), a = eventfd(1, 0), b = eventfd(1, 0), c = eventfd(1, 0), seen[1024] = {0};
    CHECK(!add(ep, a, EPOLLIN) && !add(ep, b, EPOLLIN) && !add(ep, c, EPOLLIN));
    for (int i = 0; i < 9; i++) { CHECK(epoll_wait(ep, ev, 1, 0) == 1); seen[ev[0].data.fd]++; }
    CHECK(seen[a] == 3 && seen[b] == 3 && seen[c] == 3);
}

static void timeouts(void) {
    int ep = epoll_create1(0); struct timespec t = { 0, 60000000 }; double s = secs();
    CHECK(syscall(441, ep, ev, 8, &t, 0, 8) == 0);
    double d = secs() - s; CHECK(d > 0.05 && d < 1.5);
    s = secs(); CHECK(epoll_wait(ep, ev, 8, 60) == 0); d = secs() - s; CHECK(d > 0.05 && d < 1.5);
}

static void selects(void) {   /* a hang-up alone must not make select busy or return */
    int p[2]; fd_set w; struct timeval t = { 0, 60000 };
    CHECK(!pipe2(p, O_NONBLOCK)); static char b[4096];
    while (write(p[1], b, sizeof b) > 0) ;
    FD_ZERO(&w); FD_SET(p[1], &w);
    CHECK(select(p[1] + 1, 0, &w, 0, &t) == 0);
    close(p[0]); FD_SET(p[1], &w); t.tv_usec = 60000;
    CHECK(select(p[1] + 1, 0, &w, 0, &t) == 1);
}

static void inotify(void) {
    int ep = epoll_create1(0), i = inotify_init1(IN_NONBLOCK); char b[4096];
    mkdir("/tmp/epoll-dir", 0755);
    CHECK(inotify_add_watch(i, "/tmp/epoll-dir", IN_CREATE) > 0 && !add(ep, i, EPOLLIN | EPOLLET) && now(ep) == 0);
    close(open("/tmp/epoll-dir/a", O_CREAT | O_RDWR, 0600));
    CHECK(now(ep) == 1 && now(ep) == 0);
    close(open("/tmp/epoll-dir/b", O_CREAT | O_RDWR, 0600));
    CHECK(now(ep) == 1 && now(ep) == 0 && read(i, b, sizeof b) > 0 && now(ep) == 0);
    unlink("/tmp/epoll-dir/a"); unlink("/tmp/epoll-dir/b"); rmdir("/tmp/epoll-dir");
}

static void proc_rewind(void) {   /* procps top keeps these open */
    char a[256] = "", b[256] = ""; int f = open("/proc/uptime", O_RDONLY);
    CHECK(f >= 0 && read(f, a, 255) > 0 && read(f, b, 255) == 0);
    ms(60); CHECK(!lseek(f, 0, SEEK_SET) && read(f, b, 255) > 0 && strcmp(a, b));
    ms(60); CHECK(pread(f, a, 255, 0) > 0 && strcmp(a, b));
}

/* a FIFO whose writer was there first and goes: that is the end (runc start) */
static void fifo_end(void) {
    char p[64], b[8]; snprintf(p, sizeof p, "/tmp/fifo.%d", getpid());
    CHECK(!mkfifo(p, 0600));
    pid_t c = fork();
    if (!c) { int w = open(p, O_WRONLY); ms(100); _exit(write(w, "0", 1) != 1 || (ms(100), close(w))); }
    ms(100);
    int r = open(p, O_RDONLY), e = epoll_create1(0); fcntl(r, F_SETFL, O_NONBLOCK); unlink(p);
    struct epoll_event v = { EPOLLIN | EPOLLRDHUP | EPOLLET };
    CHECK(!epoll_ctl(e, EPOLL_CTL_ADD, r, &v));
    CHECK(epoll_wait(e, &v, 1, 2000) == 1 && read(r, b, 8) == 1 && read(r, b, 8) == -1);
    CHECK(epoll_wait(e, &v, 1, 2000) == 1 && v.events & EPOLLHUP && read(r, b, 8) == 0);
}

static const struct { const char *n; void (*f)(void); } T[] = {
    { "level", level }, { "edge_pipe", edge_pipe }, { "edge_eventfd", edge_eventfd }, { "edge_timer", edge_timer },
    { "edge_socket", edge_socket }, { "edge_tcp", edge_tcp }, { "mountinfo", mountinfo }, { "closed", closed },
    { "nested", nested }, { "oneshot", oneshot }, { "added_while_waiting", added_while_waiting }, { "fair", fair },
    { "timeouts", timeouts }, { "selects", selects }, { "inotify", inotify }, { "proc_rewind", proc_rewind }, { "fifo_end", fifo_end },
};

int main(int c, char **v) {
    int bad = 0, n = 0;
    for (unsigned i = 0; i < sizeof T / sizeof *T; i++) {
        if (c > 1 && strcmp(v[1], T[i].n)) continue;
        fflush(stdout); n++;
        pid_t p = fork(); int s = 0;
        if (!p) { alarm(20); T[i].f(); _exit(0); }
        waitpid(p, &s, 0);
        printf("%-20s %s\n", T[i].n, s ? "FAIL" : "ok"); if (s) { printf("  status %#x\n", s); bad++; }
    }
    printf("epoll: %d of %d passed\n", n - bad, n);
    return bad != 0;
}
