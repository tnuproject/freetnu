/* Bugs that once stopped the machine, or broke a promise of the kernel: one
 * case each. Run as root; what an ordinary user could do is done as one.
 *   regress [CASE...]        all of them, or some
 *   regress hold             a mount namespace of its own, until it is killed
 *   regress deep DIR N       nest N directories in DIR (they stay)
 *   regress bind FROM TO     mount --bind */
#define _GNU_SOURCE
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <grp.h>
#include <poll.h>
#include <sched.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/epoll.h>
#include <sys/mount.h>
#include <sys/prctl.h>
#include <sys/select.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/resource.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#define CHECK(c) do { if (!(c)) { printf("  line %d: %s (errno %d)\n", __LINE__, #c, errno); fflush(stdout); _exit(1); } } while (0)
#define CHAIN 900
static char self[256];

static void ms(int n) { struct timespec t = { n / 1000, n % 1000 * 1000000L }; nanosleep(&t, 0); }
static void user(void) { CHECK(!setgroups(0, 0) && !setresgid(1000, 1000, 1000) && !setresuid(1000, 1000, 1000)); }
/* fork() with another exit signal */
static pid_t clone_sig(int sig) { fflush(stdout); return syscall(SYS_clone, (long)sig, 0L, 0L, 0L, 0L); }
/* FreeTNU's own system information (free, top): counts the nodes of the tree
 * (a native call only) */
static uint64_t nodes(void) { uint64_t v[9]; if (sizeof(void *) == 4) return UINT64_MAX; return syscall(505, v) ? 0 : v[7]; }
static int gone(int fd) { char b; struct pollfd p = { fd, POLLIN, 0 }; return poll(&p, 1, 20000) == 1 && read(fd, &b, 1) == 0; }

/* Each task dies with its parent: killing the first ends all, however many. */
static void t_pdeath_chain(void) {
    int up[2], st, n = 0; user();
    CHECK(!pipe(up));
    pid_t top = fork();
    if (!top) {
        for (n = 1; n < CHAIN; n++) { prctl(PR_SET_PDEATHSIG, SIGKILL); pid_t p = fork(); if (p < 0) { n = -errno; break; } if (p) for (;;) pause(); }
        prctl(PR_SET_PDEATHSIG, SIGKILL);
        (void)!write(up[1], &n, sizeof n); for (;;) pause();
    }
    close(up[1]);
    CHECK(read(up[0], &n, sizeof n) == sizeof n && n == CHAIN);
    CHECK(!kill(top, SIGKILL) && waitpid(top, &st, 0) == top && WIFSIGNALED(st) && WTERMSIG(st) == SIGKILL && gone(up[0]));
}
/* The same upwards: each task kills its parent when it ends. */
static void t_exit_chain(void) {
    int up[2], st, n = 0; user();
    CHECK(!pipe(up));
    pid_t top = fork();
    if (!top) {
        for (n = 1; n < CHAIN; n++) { pid_t p = clone_sig(SIGKILL); if (p < 0) { n = -errno; break; } if (p) for (;;) pause(); }
        (void)!write(up[1], &n, sizeof n); _exit(0);
    }
    close(up[1]);
    CHECK(read(up[0], &n, sizeof n) == sizeof n && n == CHAIN);
    CHECK(waitpid(top, &st, 0) == top && WIFSIGNALED(st) && WTERMSIG(st) == SIGKILL && gone(up[0]));
}
/* The exit signal is for the parent that asked for it: not for init, which
 * inherits the child, nor for another program the parent has become. */
static void t_exit_signal(void) {
    int st; char b[300] = { 0 }; user();
    pid_t p = fork();
    if (!p) { if (!clone_sig(SIGKILL)) { ms(100); _exit(0); } _exit(0); }
    CHECK(waitpid(p, &st, 0) == p && st == 0);
    ms(300);
    int f = open("/proc/1/stat", O_RDONLY); CHECK(f >= 0 && read(f, b, 299) > 0 && !strstr(b, ") Z ")); close(f);
    p = fork();
    if (!p) { if (!clone_sig(SIGKILL)) { ms(200); _exit(0); } execl(self, self, "sleep", (char *)0); _exit(9); }
    CHECK(waitpid(p, &st, 0) == p && WIFEXITED(st) && WEXITSTATUS(st) == 7);
}

static int deep(const char *dir, int n) {
    if (chdir(dir)) return -1;
    for (int i = 0; i < n; i++) if (mkdir("d", 0755) || chdir("d")) return i;
    return n;
}
/* Everything that walks the tree: counting, saving, making room, renaming. */
static void t_deep_tree(void) {
    user(); mkdir("/tmp/regress", 0755);
    CHECK(deep("/tmp/regress", 3900) == 3900);
    CHECK(nodes() > 3900);
    sync();
    CHECK(!rename("/tmp/regress/d", "/tmp/regress/e") && rename("/tmp/regress/e", "/tmp/regress/e/d/x") == -1 && errno == EINVAL);
    if (!access("/home/liveuser", W_OK)) CHECK(!rename("/tmp/regress/e", "/home/liveuser/regress") && nodes() > 3900 && !rename("/home/liveuser/regress", "/tmp/regress/e"));
    CHECK(!rename("/tmp/regress/e", "/tmp/regress/d"));
    for (int i = 0; i < 3900; i++) CHECK(!chdir("..") && !rmdir("d"));
    CHECK(!chdir("/tmp") && !rmdir("/tmp/regress"));
}

static int list(const char *p) { DIR *d = opendir(p); int n = 0; if (!d) return -1; while (readdir(d)) n++; closedir(d); return n; }
/* Bind mounts that show a directory inside itself. */
static void t_bind_loop(void) {
    struct stat a, b;
    CHECK(!mkdir("/tmp/regb", 0755) && !mkdir("/tmp/regb/b", 0755) && !mkdir("/tmp/regb/r", 0755) && !mkdir("/tmp/regb/b/inner", 0755));
    CHECK(!mount("/tmp/regb", "/tmp/regb/b", 0, MS_BIND, 0));
    CHECK(!mount("/tmp/regb", "/tmp/regb/b", 0, MS_BIND, 0)); /* covers the directory it is in */
    CHECK(!stat("/tmp/regb", &a) && !stat("/tmp/regb/b/b/b", &b) && a.st_ino == b.st_ino && list("/tmp/regb/b") == 4);
    CHECK(!mount("/", "/tmp/regb/r", 0, MS_BIND, 0) && !mount("/", "/tmp/regb/r", 0, MS_BIND, 0));
    CHECK(list("/tmp/regb/r") > 5 && nodes() > 100);
    sync();
    CHECK(rmdir("/tmp/regb/b") == -1 && errno == EBUSY);
    mkdir("/regy", 0755);
    CHECK(!mount("/", "/regy", 0, MS_BIND, 0) && !mount("/", "/regy", 0, MS_BIND, 0) && nodes() > 100);
    int f = open("/tmp/regb/f", O_CREAT | O_WRONLY, 0644); close(f);
    CHECK(mount("/tmp/regb/f", "/tmp/regb/b", 0, MS_BIND, 0) == -1 && errno == ENOTDIR);
    CHECK(!umount("/regy") && !umount("/regy") && !umount("/tmp/regb/r") && !umount("/tmp/regb/r") && !umount("/tmp/regb/b") && !umount("/tmp/regb/b"));
    CHECK(list("/tmp/regb/b") == 3 && !unlink("/tmp/regb/f") && !rmdir("/regy") && !rmdir("/tmp/regb/b/inner") && !rmdir("/tmp/regb/b") && !rmdir("/tmp/regb/r") && !rmdir("/tmp/regb"));
}
/* A child that nobody waited for yet is in no mount any more. */
static void t_zombie_mount(void) {
    char p[64], b[64]; siginfo_t i;
    CHECK(!unshare(CLONE_NEWNS) && !mount("t", "/mnt", "tmpfs", 0, 0));
    pid_t c = fork(); if (!c) { CHECK(!chdir("/mnt")); _exit(0); }
    CHECK(!waitid(P_PID, c, &i, WEXITED | WNOWAIT));
    CHECK(!umount("/mnt"));
    snprintf(p, sizeof p, "/proc/%d/mountinfo", c); int f = open(p, O_RDONLY);
    CHECK(f >= 0 && read(f, b, sizeof b) == 0);
    snprintf(p, sizeof p, "/proc/%d/root", c); CHECK(readlink(p, b, sizeof b) == -1);
    CHECK(waitpid(c, 0, 0) == c);
}

static int fds(void) { return list("/proc/self/fd"); }
static int send_fds(int s, const int *fd, int n) {
    char c[CMSG_SPACE(16 * sizeof(int))] = { 0 }; struct iovec v = { "x", 1 };
    struct msghdr m = { .msg_iov = &v, .msg_iovlen = 1, .msg_control = c, .msg_controllen = CMSG_SPACE(n * sizeof(int)) };
    struct cmsghdr *h = CMSG_FIRSTHDR(&m); h->cmsg_level = SOL_SOCKET; h->cmsg_type = SCM_RIGHTS; h->cmsg_len = CMSG_LEN(n * sizeof(int));
    memcpy(CMSG_DATA(h), fd, n * sizeof(int));
    return sendmsg(s, &m, 0);
}
/* Descriptors that do not fit in the control buffer are closed, and
 * MSG_CTRUNC says so: none is left in the table without a word. */
static void t_ctrunc(void) {
    int s[2], three[3] = { 0, 1, 2 }, got[3]; char b[8], c[CMSG_SPACE(sizeof got)]; struct iovec v = { b, 8 };
    static const struct { int room, take, trunc; } T[] = { { 0, 0, 1 }, { 4, 0, 1 }, { CMSG_LEN(0), 0, 1 }, { CMSG_LEN(4), 1, 1 }, { CMSG_LEN(8), 2, 1 }, { CMSG_LEN(12), 3, 0 }, { CMSG_SPACE(12), 3, 0 } };
    CHECK(!socketpair(AF_UNIX, SOCK_STREAM, 0, s));
    int before = fds();
    for (unsigned i = 0; i < sizeof T / sizeof *T; i++) {
        struct msghdr m = { .msg_iov = &v, .msg_iovlen = 1, .msg_control = T[i].room ? c : 0, .msg_controllen = T[i].room };
        CHECK(send_fds(s[0], three, 3) == 1 && recvmsg(s[1], &m, 0) == 1);
        if (!!(m.msg_flags & MSG_CTRUNC) != T[i].trunc || fds() != before + T[i].take) { printf("  room %d: flags %#x, %d descriptors\n", T[i].room, m.msg_flags, fds() - before); _exit(1); }
        struct cmsghdr *h = m.msg_controllen >= sizeof *h ? CMSG_FIRSTHDR(&m) : 0;
        CHECK(!h == !T[i].take);
        if (h) { CHECK(h->cmsg_len == CMSG_LEN(T[i].take * 4) && h->cmsg_type == SCM_RIGHTS); memcpy(got, CMSG_DATA(h), T[i].take * 4); for (int k = 0; k < T[i].take; k++) CHECK(!close(got[k])); }
    }
}
/* A socket in the queue of a socket in the queue of a socket ... */
static void t_fd_nest(void) {
    int s[2], in = -1; user();
    for (int i = 0; i < 5000; i++) {
        CHECK(!socketpair(AF_UNIX, SOCK_DGRAM, 0, s));
        if (in >= 0) { CHECK(send_fds(s[0], &in, 1) == 1); close(in); }
        close(s[0]); in = s[1];
    }
    close(in);
}
/* Epoll sets inside each other, made from the outermost in. */
static void t_epoll_nest(void) {
    struct epoll_event e = { .events = EPOLLIN }; user();
    int top = epoll_create1(0), up = top, n = 1, in;
    for (;; n++) {
        in = epoll_create1(0); CHECK(in >= 0);
        if (epoll_ctl(up, EPOLL_CTL_ADD, in, &e)) break;
        CHECK(n < 100); up = in;
    }
    CHECK(errno == ELOOP && n == 5); /* as many as on Linux */
    int p[2]; CHECK(!pipe(p) && !epoll_ctl(up, EPOLL_CTL_ADD, p[0], &e) && !epoll_wait(top, &e, 1, 0) && write(p[1], "x", 1) == 1 && epoll_wait(top, &e, 1, 0) == 1);
}

static volatile sig_atomic_t hits; static void on_sig(int s) { (void)s; hits++; }
static int blocked(int s) { sigset_t m; sigprocmask(0, 0, &m); return sigismember(&m, s); }
static int waits(int how, int fd, int timeout, const sigset_t *mask) {
    struct timespec t = { timeout / 1000, timeout % 1000 * 1000000L }, *tp = timeout < 0 ? 0 : &t;
    if (how == 0) { struct pollfd p = { fd, POLLIN, 0 }; return ppoll(&p, 1, tp, mask); }
    if (how == 1) { fd_set r; FD_ZERO(&r); FD_SET(fd, &r); return pselect(fd + 1, &r, 0, 0, tp, mask); }
    struct epoll_event e = { .events = EPOLLIN }; int ep = epoll_create1(0), r; CHECK(!epoll_ctl(ep, EPOLL_CTL_ADD, fd, &e));
    if (how == 2) r = epoll_pwait(ep, &e, 1, timeout, mask);
    else { int64_t t64[2] = { t.tv_sec, t.tv_nsec }; r = syscall(441, ep, &e, 1L, tp ? t64 : 0, mask, 8L); }
    int no = errno; close(ep); errno = no; return r;
}
/* The mask of ppoll, pselect, epoll_pwait and epoll_pwait2 is in force while
 * they wait, and only then (sshd waits for its children like this). */
static void t_wait_mask(void) {
    int p[2]; sigset_t chld, usr, none, all; struct sigaction a = { .sa_handler = on_sig, .sa_flags = SA_RESTART };
    sigemptyset(&none); sigfillset(&all); sigemptyset(&chld); sigaddset(&chld, SIGCHLD); sigemptyset(&usr); sigaddset(&usr, SIGUSR1);
    CHECK(!pipe(p) && !sigaction(SIGCHLD, &a, 0) && !sigaction(SIGUSR1, &a, 0) && !sigprocmask(SIG_BLOCK, &chld, 0));
    for (int how = 0; how < 4; how++) {
        printf("  %s\n", (const char *[]){ "ppoll", "pselect", "epoll_pwait", "epoll_pwait2" }[how]);
        hits = 0; pid_t c = fork(); if (!c) { ms(100); _exit(0); }
        CHECK(waits(how, p[0], 10000, &none) == -1 && errno == EINTR && hits == 1 && blocked(SIGCHLD)); /* woken while waiting */
        CHECK(waitpid(c, 0, 0) == c);
        c = fork(); if (!c) _exit(0);
        CHECK(waitpid(c, 0, 0) == c && hits == 1);
        CHECK(waits(how, p[0], 0, 0) == 0 && hits == 1 && waits(how, p[0], 50, &chld) == 0 && hits == 1);       /* not let in */
        CHECK(write(p[1], "x", 1) == 1 && waits(how, p[0], -1, &none) == 1 && hits == 1 && blocked(SIGCHLD));  /* ready: that comes first */
        char b; CHECK(read(p[0], &b, 1) == 1);
        CHECK(waits(how, p[0], 0, &none) == -1 && errno == EINTR && hits == 2 && blocked(SIGCHLD));            /* pending, no waiting */
        CHECK(waits(how, p[0], 50, &none) == 0 && hits == 2 && blocked(SIGCHLD) && !blocked(SIGUSR1));         /* timeout */
        c = fork(); if (!c) { ms(50); kill(getppid(), SIGUSR1); _exit(0); }
        CHECK(waits(how, p[0], 200, &all) == 0 && hits == 3 && !blocked(SIGUSR1));                            /* kept out until the end */
        CHECK(waitpid(c, 0, 0) == c);
        waits(how, p[0], 0, &none); hits = 0;
        /* a signal that is ignored ends nothing */
        signal(SIGCHLD, SIG_DFL); c = fork(); if (!c) { ms(50); _exit(0); }
        CHECK(waits(how, p[0], 200, &none) == 0 && blocked(SIGCHLD) && waitpid(c, 0, 0) == c);
        CHECK(!sigaction(SIGCHLD, &a, 0) && waits(how, p[0], 0, &none) <= 0);
        CHECK(waits(how, p[0], 0, (void *)8) == -1 && errno == EFAULT && blocked(SIGCHLD));
    }
    struct pollfd q = { p[0], POLLIN, 0 }; struct timespec z = { 0, 0 };
    CHECK(syscall(SYS_ppoll, &q, 1L, &z, &none, 4L) == -1 && errno == EINVAL);
}
/* a jump into data ends the program (it was tried again and again, for ever) */
static void t_jump_data(void) {
    static char data[4096] = { (char)0xc3 };
    pid_t c = fork(); int st = 0;
    if (!c) { void (*f)(void); void *d = data; memcpy(&f, &d, sizeof f); alarm(5); f(); _exit(0); }
    CHECK(waitpid(c, &st, 0) == c && WIFSIGNALED(st) && WTERMSIG(st) == SIGSEGV);
    signal(SIGSEGV, on_sig);
}
/* pwrite to a file opened with O_APPEND goes to its end; the limit of a file's size */
static void t_file_ends(void) {
    char b[16] = ""; int f = open("/tmp/ends", O_RDWR | O_CREAT | O_TRUNC | O_APPEND, 0600);
    CHECK(f >= 0 && write(f, "abc", 3) == 3 && pwrite(f, "def", 3, 0) == 3 && pread(f, b, 16, 0) == 6 && !memcmp(b, "abcdef", 6));
    struct rlimit was, r; CHECK(!getrlimit(RLIMIT_FSIZE, &was)); r = was; r.rlim_cur = 8; CHECK(!setrlimit(RLIMIT_FSIZE, &r));
    signal(SIGXFSZ, on_sig); hits = 0;
    CHECK(write(f, "ghij", 4) == 2 && hits == 0);
    CHECK(write(f, "k", 1) == -1 && errno == EFBIG && hits == 1);
    CHECK(ftruncate(f, 9) == -1 && errno == EFBIG && hits == 2 && !ftruncate(f, 7) && lseek(f, 0, SEEK_END) == 7);
    CHECK(!setrlimit(RLIMIT_FSIZE, &was) && write(f, "ghij", 4) == 4);
    close(f); unlink("/tmp/ends");
}
static const struct { const char *n; void (*f)(void); } T[] = {
    { "jump-data", t_jump_data }, { "file-ends", t_file_ends },
    { "pdeath-chain", t_pdeath_chain }, { "exit-chain", t_exit_chain }, { "exit-signal", t_exit_signal }, { "deep-tree", t_deep_tree },
    { "bind-loop", t_bind_loop }, { "zombie-mount", t_zombie_mount }, { "ctrunc", t_ctrunc }, { "fd-nest", t_fd_nest },
    { "epoll-nest", t_epoll_nest }, { "wait-mask", t_wait_mask },
};

int main(int c, char **v) {
    if (c > 1 && !strcmp(v[1], "sleep")) { ms(600); return 7; }
    if (c > 1 && !strcmp(v[1], "hold")) { if (unshare(CLONE_NEWNS)) { perror("unshare"); return 1; } puts("holding"); fflush(stdout); for (;;) pause(); }
    if (c > 3 && !strcmp(v[1], "bind")) { if (mount(v[2], v[3], 0, MS_BIND, 0)) { perror(v[3]); return 1; } return 0; }
    if (c > 3 && !strcmp(v[1], "deep")) { int n = deep(v[2], atoi(v[3])); printf("deep: %d\n", n); return n != atoi(v[3]); }
    CHECK(readlink("/proc/self/exe", self, sizeof self - 1) > 0);
    int bad = 0, n = 0;
    for (unsigned i = 0; i < sizeof T / sizeof *T; i++) {
        int want = c < 2; for (int k = 1; k < c; k++) want |= !strcmp(v[k], T[i].n);
        if (!want) continue;
        fflush(stdout); n++;
        pid_t p = fork(); int st = -1;
        if (!p) { alarm(120); T[i].f(); fflush(stdout); _exit(0); }
        waitpid(p, &st, 0);
        printf("%s %s\n", st ? "FAIL" : "ok  ", T[i].n);
        if (st) { printf("  status %#x\n", st); bad++; }
    }
    printf("regress (%d bit): %d ran, %d failed\n", (int)sizeof(void *) * 8, n, bad);
    return bad != 0;
}
