/* Everyday system calls, built twice (x86_64 and i386): a quick check that a
 * kernel change did not break ordinary programs. Prints one line per case. */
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
#include <sys/mman.h>
#include <sys/select.h>
#include <sys/shm.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/un.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#define CHECK(c) do { if (!(c)) { printf("  line %d: %s (errno %d)\n", __LINE__, #c, errno); fflush(stdout); _exit(1); } } while (0)
static char self[256];

static void t_files(void) {
    char b[64] = { 0 }; struct stat s;
    int f = open("/tmp/basics.tmp", O_RDWR | O_CREAT | O_TRUNC, 0600);
    CHECK(f >= 0 && write(f, "hello world", 11) == 11 && lseek(f, 6, SEEK_SET) == 6 && read(f, b, 5) == 5 && !strcmp(b, "world"));
    CHECK(fstat(f, &s) == 0 && s.st_size == 11 && S_ISREG(s.st_mode) && ftruncate(f, 5) == 0 && fstat(f, &s) == 0 && s.st_size == 5);
    char *m = mmap(0, 4096, PROT_READ, MAP_PRIVATE, f, 0);
    CHECK(m != MAP_FAILED && !memcmp(m, "hello", 6));
    CHECK(close(f) == 0 && unlink("/tmp/basics.tmp") == 0 && stat("/tmp/basics.tmp", &s) == -1 && errno == ENOENT);
}
static void t_fork_exec(void) {
    int p[2], st; char b[32] = { 0 };
    CHECK(pipe(p) == 0);
    pid_t c = fork();
    if (c == 0) { dup2(p[1], 1); close(p[0]); close(p[1]); setenv("BASICS", "envok", 1); execl(self, self, "echo", (char *)0); _exit(9); }
    close(p[1]);
    int n = 0, r; while ((r = read(p[0], b + n, sizeof b - 1 - n)) > 0) n += r;
    CHECK(waitpid(c, &st, 0) == c && WIFEXITED(st) && WEXITSTATUS(st) == 7 && !strcmp(b, "envok"));
}
static volatile sig_atomic_t got; static void *volatile got_addr;
static void on_sig(int s, siginfo_t *i, void *c) { got = s; got_addr = i->si_addr; }
static void on_fault(int s, siginfo_t *i, void *c) { got = s; mprotect((void *)((uintptr_t)i->si_addr & ~4095UL), 4096, PROT_READ | PROT_WRITE); }
static void t_signals(void) {
    struct sigaction a = { .sa_sigaction = on_sig, .sa_flags = SA_SIGINFO }; sigset_t set, old, pend;
    double x = 1.5; volatile double y = x * 3;
    CHECK(sigaction(SIGUSR1, &a, 0) == 0 && raise(SIGUSR1) == 0 && got == SIGUSR1 && y == 4.5);
    got = 0; sigemptyset(&set); sigaddset(&set, SIGUSR1);
    CHECK(sigprocmask(SIG_BLOCK, &set, &old) == 0 && raise(SIGUSR1) == 0 && got == 0 && sigpending(&pend) == 0 && sigismember(&pend, SIGUSR1));
    CHECK(sigprocmask(SIG_SETMASK, &old, 0) == 0 && got == SIGUSR1);
    CHECK(sigaction(SIGALRM, &a, 0) == 0); alarm(1); CHECK(pause() == -1 && errno == EINTR && got == SIGALRM);
    /* a write fault repaired by the handler */
    a.sa_sigaction = on_fault; CHECK(sigaction(SIGSEGV, &a, 0) == 0);
    volatile char *m = mmap(0, 8192, PROT_READ, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    m[5000] = 3; CHECK(got == SIGSEGV && m[5000] == 3);
}
static void t_memory(void) {
    char *m = mmap(0, 3 * 4096, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    CHECK(m != MAP_FAILED); memset(m, 7, 3 * 4096);
    CHECK(munmap(m + 4096, 4096) == 0);
    char *n = mremap(m, 4096, 1 << 20, MREMAP_MAYMOVE);
    CHECK(n != MAP_FAILED && n[4095] == 7 && n[4096] == 0); n[(1 << 20) - 1] = 1;
    CHECK(mprotect(n, 4096, PROT_READ) == 0 && n[0] == 7 && munmap(n, 1 << 20) == 0 && munmap(m + 8192, 4096) == 0);
    long b = syscall(SYS_brk, 0); /* (musl's sbrk does not grow the heap) */
    CHECK(syscall(SYS_brk, b + 100000) == b + 100000); memset((void *)b, 1, 100000); CHECK(syscall(SYS_brk, b) == b);
    char *big = malloc(30 << 20); CHECK(big); memset(big, 2, 30 << 20); free(big);
    int id = shmget(IPC_PRIVATE, 8192, 0600 | IPC_CREAT); int *s = shmat(id, 0, 0); CHECK(id >= 0 && s != (void *)-1);
    pid_t c = fork(); if (c == 0) { s[1000] = 42; _exit(0); }
    waitpid(c, 0, 0); CHECK(s[1000] == 42 && shmdt(s) == 0 && shmctl(id, IPC_RMID, 0) == 0);
}
static int count; static pthread_mutex_t mu = PTHREAD_MUTEX_INITIALIZER; static __thread int mine;
static void *work(void *a) { mine = (int)(intptr_t)a; for (int i = 0; i < 2000; i++) { pthread_mutex_lock(&mu); count++; pthread_mutex_unlock(&mu); } return (void *)(intptr_t)mine; }
static void t_threads(void) {
    pthread_t t[8]; void *r;
    for (intptr_t i = 0; i < 8; i++) CHECK(pthread_create(&t[i], 0, work, (void *)(i + 1)) == 0);
    for (intptr_t i = 0; i < 8; i++) CHECK(pthread_join(t[i], &r) == 0 && (intptr_t)r == i + 1);
    CHECK(count == 16000 && mine == 0);
}
static int send_fd(int s, const char *text, int fd) {
    char c[CMSG_SPACE(sizeof fd)] = {0};
    struct iovec v = {(void *)text, strlen(text)};
    struct msghdr m = {.msg_iov = &v, .msg_iovlen = 1, .msg_control = c, .msg_controllen = sizeof c};
    struct cmsghdr *h = CMSG_FIRSTHDR(&m);
    h->cmsg_level = SOL_SOCKET; h->cmsg_type = SCM_RIGHTS; h->cmsg_len = CMSG_LEN(sizeof fd);
    memcpy(CMSG_DATA(h), &fd, sizeof fd);
    return sendmsg(s, &m, 0);
}
/* The bytes read; *fd: the descriptor that came with them, or -1. */
static int recv_fd(int s, char *b, int n, int *fd) {
    char c[CMSG_SPACE(sizeof *fd)];
    struct iovec v = {b, n};
    struct msghdr m = {.msg_iov = &v, .msg_iovlen = 1, .msg_control = c, .msg_controllen = sizeof c};
    int r = recvmsg(s, &m, 0);
    struct cmsghdr *h = r < 0 ? 0 : CMSG_FIRSTHDR(&m);
    *fd = -1;
    if (h) memcpy(fd, CMSG_DATA(h), sizeof *fd);
    return r;
}
static int same(int a, int b) { struct stat x, y; return fstat(a, &x) == 0 && fstat(b, &y) == 0 && x.st_ino == y.st_ino; }

/* Descriptors stay with the bytes they were sent with (sshd passes a
 * terminal right after an ordinary message on the same socket). */
static void t_fd_passing(void) {
    int s[2], p[2], fd;
    char b[32];
    CHECK(socketpair(AF_UNIX, SOCK_STREAM, 0, s) == 0 && pipe(p) == 0);
    CHECK(write(s[0], "head", 4) == 4 && send_fd(s[0], "1", p[0]) == 1 && send_fd(s[0], "2", p[1]) == 1 && write(s[0], "tail", 4) == 4);
    CHECK(read(s[1], b, 4) == 4 && !memcmp(b, "head", 4));
    CHECK(recv_fd(s[1], b, 1, &fd) == 1 && b[0] == '1' && same(fd, p[0])); close(fd);
    CHECK(recv_fd(s[1], b, 32, &fd) == 1 && b[0] == '2' && same(fd, p[1])); close(fd);
    CHECK(recv_fd(s[1], b, 32, &fd) == 4 && fd == -1 && !memcmp(b, "tail", 4));
    /* bytes before, then half of a message with a descriptor */
    CHECK(write(s[0], "ab", 2) == 2 && send_fd(s[0], "cdef", p[0]) == 4 && write(s[0], "gh", 2) == 2);
    CHECK(recv_fd(s[1], b, 4, &fd) == 4 && !memcmp(b, "abcd", 4) && same(fd, p[0])); close(fd);
    CHECK(recv_fd(s[1], b, 32, &fd) == 4 && fd == -1 && !memcmp(b, "efgh", 4));
    /* read() cannot take one: it is closed, and the end of the pipe is seen */
    CHECK(send_fd(s[0], "x", p[1]) == 1 && close(p[1]) == 0 && read(s[1], b, 32) == 1 && read(p[0], b, 1) == 0);
    close(p[0]); close(s[0]); close(s[1]);
}

static void t_sockets(void) {
    int s[2]; char b[8] = { 0 };
    CHECK(socketpair(AF_UNIX, SOCK_STREAM, 0, s) == 0 && write(s[0], "ping", 4) == 4);
    struct pollfd p = { s[1], POLLIN, 0 }; CHECK(poll(&p, 1, 1000) == 1 && (p.revents & POLLIN) && read(s[1], b, 8) == 4 && !strcmp(b, "ping"));
    fd_set f; FD_ZERO(&f); FD_SET(s[1], &f); struct timeval tv = { 0, 20000 };
    CHECK(select(s[1] + 1, &f, 0, 0, &tv) == 0);
}
static void t_time(void) {
    struct timespec a, b, d = { 0, 50000000 };
    CHECK(clock_gettime(CLOCK_MONOTONIC, &a) == 0 && nanosleep(&d, 0) == 0 && clock_gettime(CLOCK_MONOTONIC, &b) == 0);
    long ms = (b.tv_sec - a.tv_sec) * 1000 + (b.tv_nsec - a.tv_nsec) / 1000000;
    CHECK(ms >= 45 && time(0) > 1000000000);
}

int main(int c, char **v) {
    if (c > 1 && !strcmp(v[1], "echo")) { fputs(getenv("BASICS"), stdout); return 7; }
    CHECK(readlink("/proc/self/exe", self, sizeof self - 1) > 0);
    static const struct { const char *n; void (*f)(void); } t[] = { { "files", t_files }, { "fork-exec", t_fork_exec }, { "signals", t_signals },
        { "memory", t_memory }, { "threads", t_threads }, { "sockets", t_sockets }, { "fd-passing", t_fd_passing }, { "time", t_time } };
    int failed = 0, n = sizeof t / sizeof *t;
    for (int i = 0; i < n; i++) {
        fflush(stdout); pid_t p = fork(); int st = -1;
        if (p == 0) { t[i].f(); fflush(stdout); _exit(0); }
        waitpid(p, &st, 0);
        printf("%s %s\n", st ? "FAIL" : "ok  ", t[i].n); failed += st != 0;
    }
    printf("basics (%d bit): %d ran, %d failed\n", (int)sizeof(void *) * 8, n, failed);
    return failed != 0;
}
