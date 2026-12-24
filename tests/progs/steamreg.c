/* What Wine, the Steam client and Proton rely on, one check per kernel fix
 * made for them. Prints "ok"/"FAIL" per check and "STEAMREG-OK n/n".
 * Built for x86_64 and i386 by tests/progs/build.sh; tests/qemu/steamreg.txt runs it. */
#define _GNU_SOURCE
#include <sys/mman.h>
#include <setjmp.h>
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <netinet/in.h>
#include <pthread.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/uio.h>
#include <sys/wait.h>
#include <unistd.h>

static int ran, failed;
static void check(const char *name, int ok) { ran++; if (!ok) failed++; printf("%s %s\n", ok ? "ok  " : "FAIL", name); fflush(stdout); }

/* A blocking write to a pipe returns only when everything is written, however
 * large (wineserver requests larger than the pipe: "partial write 65536");
 * a non-blocking write of up to PIPE_BUF bytes is all or nothing. */
static void pipe_writes(void) {
    int p[2]; if (pipe(p)) { check("pipe", 0); return; }
    enum { N = 300000 };
    char *big = malloc(N); for (int i = 0; i < N; i++) big[i] = (char)(i * 7);
    pid_t c = fork();
    if (!c) {
        close(p[1]); usleep(200000);
        char *got = malloc(N); int n = 0, r;
        while (n < N && (r = read(p[0], got + n, N - n)) > 0) { n += r; usleep(1000); }
        _exit(n == N && !memcmp(got, big, N) ? 0 : 1);
    }
    struct iovec v[2] = {{big, 100}, {big + 100, N - 100}};
    ssize_t w = writev(p[1], v, 2);
    close(p[1]);
    int st = -1; waitpid(c, &st, 0);
    if (w != N || !WIFEXITED(st) || WEXITSTATUS(st)) printf("     wrote %ld of %d, reader status 0x%x\n", (long)w, N, st);
    check("blocking pipe write of 300000 bytes is complete", w == N && WIFEXITED(st) && WEXITSTATUS(st) == 0);
    close(p[0]);

    if (pipe2(p, O_NONBLOCK)) { check("pipe2", 0); return; }
    int total = 0; ssize_t r;
    while ((r = write(p[1], big, 1000)) == 1000) total += 1000;      /* fill in records of 1000 bytes */
    int full = r < 0 && errno == EAGAIN;
    char tmp[4096]; int rd = (int)read(p[0], tmp, 1500);              /* make room, but for less than a page */
    r = write(p[1], big, 4096);
    if (!(full && rd == 1500 && r < 0 && errno == EAGAIN)) printf("     filled %d (full %d), read %d, then write returned %ld errno %d\n", total, full, rd, (long)r, errno);
    check("non-blocking pipe: a write of PIPE_BUF bytes is all or nothing", full && rd == 1500 && r < 0 && errno == EAGAIN && total >= 4096);
    close(p[0]); close(p[1]);
    free(big);
}

/* The link a descriptor stands for, asked without a name (Steam's containers
 * follow every link of a path like this). */
static void link_by_fd(void) {
    char b[64] = ""; unlink("/tmp/steamreg-l"); symlink("usr/x", "/tmp/steamreg-l");
    int fd = open("/tmp/steamreg-l", O_PATH | O_NOFOLLOW), dir = open("/tmp", O_PATH);
    ssize_t n = readlinkat(fd, "", b, sizeof b);
    int plain = readlinkat(dir, "", b + 32, 8) == -1 && errno == ENOENT;
    int nodir = open("/tmp/steamreg-l", O_DIRECTORY | O_NOFOLLOW) == -1 && errno == ENOTDIR;
    if (n != 5 || !plain || !nodir) printf("     n %ld plain %d nodir %d\n", (long)n, plain, nodir);
    check("readlinkat without a name reads the link behind the descriptor", n == 5 && !memcmp(b, "usr/x", 5) && plain && nodir);
    close(fd); close(dir); unlink("/tmp/steamreg-l");
}

/* The end of the heap (brk) belongs to the process: a thread sees what another
 * thread did, and nothing moves back (glibc's malloc in a program with threads). */
static void *grow(void *a) { (void)a; return (void *)syscall(SYS_brk, syscall(SYS_brk, 0) + 0x5000); }
static void heap_of_threads(void) {
    long a = syscall(SYS_brk, 0), end = 0; int good = 1;
    for (int i = 1; i <= 8; i++) {
        pthread_t t; void *r;
        pthread_create(&t, 0, grow, 0); pthread_join(t, &r);
        end = syscall(SYS_brk, 0);
        good &= end == (long)r && end == a + i * 0x5000L;
        if (good) memset((void *)(end - 0x5000), i, 0x5000);
    }
    for (int i = 1; good && i <= 8; i++) good &= *(char *)(a + i * 0x5000L - 1) == i;
    check("threads share the end of the heap", good);
    pid_t c = fork();
    if (!c) _exit(syscall(SYS_brk, end + 0x1000) == end + 0x1000 ? 0 : 1);
    int st = 1; waitpid(c, &st, 0);
    check("a child has its own", st == 0 && syscall(SYS_brk, 0) == end);
    check("the heap shrinks", syscall(SYS_brk, a) == a && syscall(SYS_brk, 0) == a);
}

/* What Chromium and Steam's shared memory ask /proc. */
static void proc_files(void) {
    struct stat a, b; int st = 1;
    pid_t c = fork();
    if (!c) { pause(); _exit(0); }
    char p[64]; snprintf(p, sizeof p, "/proc/%d/ns/pid", c);
    int same = !stat("/proc/self/ns/pid", &a) && !stat(p, &b) && a.st_ino == b.st_ino && a.st_dev == b.st_dev && a.st_ino > 4000000000u;
    snprintf(p, sizeof p, "/proc/%d/oom_score_adj", c);
    int f = open(p, O_RDWR); char t[256] = "";
    int adj = f >= 0 && write(f, "300", 3) == 3 && lseek(f, 0, SEEK_SET) == 0 && read(f, t, 255) == 4 && !memcmp(t, "300\n", 4);
    close(f);
    int alive = kill(c, 0) == 0; kill(c, SIGKILL); waitpid(c, &st, 0);
    check("processes of a namespace see one number for it", same);
    check("oom_score_adj of another process", adj);
    check("kill(pid, 0) tells the living from the dead", alive && WTERMSIG(st) == SIGKILL && kill(c, 0) == -1 && errno == ESRCH);
    f = open("/proc/self/stat", O_RDONLY); lseek(f, 7, SEEK_SET);
    snprintf(p, sizeof p, "/proc/self/fdinfo/%d", f);
    int g = open(p, O_RDONLY); memset(t, 0, sizeof t); if (read(g, t, 255) < 0) t[0] = 0;
    int pos = strstr(t, "pos:\t7\n") != 0; close(g); close(f);
    if (!(c = fork())) _exit(chroot("/proc/self/fdinfo/") ? errno == EPERM ? 0 : 1 : chdir("/") ? 2 : 0);
    waitpid(c, &st, 0);
    check("fdinfo", pos && st == 0);
}

/* getaddrinfo asks one IPv6 socket for its address towards IPv6 and IPv4. */
/* lsof accepts these tables only with the column names Linux gives them */
static void net_tables(void) {
    const struct { const char *file, *third; } t[] = {{"/proc/net/tcp", "rem_address"}, {"/proc/net/udp", "rem_address"}, {"/proc/net/tcp6", "remote_address"}, {"/proc/net/udp6", "remote_address"}};
    int good = 1;
    for (int i = 0; i < 4; i++) {
        char l[512], a[40], b[40], c[40];
        FILE *f = fopen(t[i].file, "r");
        if (!f || !fgets(l, sizeof l, f) || sscanf(l, "%39s %39s %39s", a, b, c) != 3 || strcmp(b, "local_address") || strcmp(c, t[i].third)) good = 0;
        if (f) fclose(f);
    }
    check("names of the columns in /proc/net/tcp and its like", good);
}

/* why an access failed, as the handler sees it: Go and Java tell a null pointer by it */
static sigjmp_buf back; static siginfo_t seen;
static void fault(int s, siginfo_t *i, void *u) { (void)s; (void)u; seen = *i; siglongjmp(back, 1); }
static void fault_codes(void) {
    struct sigaction sa = { .sa_sigaction = fault, .sa_flags = SA_SIGINFO }, old;
    sigaction(SIGSEGV, &sa, &old);
    char *ro = mmap(0, 4096, PROT_READ, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0); int ok = 1;
    if (!sigsetjmp(back, 1)) { *(volatile int *)0 = 1; ok = 0; }
    ok &= seen.si_code == SEGV_MAPERR && seen.si_addr == 0;
    if (!sigsetjmp(back, 1)) { *(volatile char *)ro = 1; ok = 0; }
    ok &= seen.si_code == SEGV_ACCERR && seen.si_addr == ro;
    if (!sigsetjmp(back, 1)) { __asm__ volatile("hlt"); ok = 0; }
    ok &= seen.si_code == SI_KERNEL && seen.si_addr == 0;
    sigaction(SIGSEGV, &old, 0); munmap(ro, 4096);
    check("si_code and si_addr of a fault", ok);
}

static void source_address(void) {
    int s = socket(AF_INET6, SOCK_DGRAM, 0); struct sockaddr_in6 six = { .sin6_family = AF_INET6, .sin6_port = htons(9), .sin6_addr = IN6ADDR_LOOPBACK_INIT }, me;
    struct sockaddr none = { .sa_family = AF_UNSPEC }; socklen_t l = sizeof me;
    int ok = !connect(s, (void *)&six, sizeof six) && !getsockname(s, (void *)&me, &l) && IN6_IS_ADDR_LOOPBACK(&me.sin6_addr);
    ok &= !connect(s, &none, sizeof none);
    memset(&six.sin6_addr, 0, 16); six.sin6_addr.s6_addr[10] = six.sin6_addr.s6_addr[11] = 255; six.sin6_addr.s6_addr[12] = 127; six.sin6_addr.s6_addr[15] = 1;
    l = sizeof me;
    ok &= !connect(s, (void *)&six, sizeof six) && !getsockname(s, (void *)&me, &l) && IN6_IS_ADDR_V4MAPPED(&me.sin6_addr);
    close(s);
    check("a socket's own address after another connect", ok);
}

int main(void) {
    signal(SIGPIPE, SIG_IGN);
    pipe_writes();
    heap_of_threads();
    link_by_fd();
    proc_files();
    net_tables();
    fault_codes();
    source_address();
    printf(failed ? "STEAMREG-FAILED %d of %d (%d-bit)\n" : "STEAMREG-OK %d/%d (%d-bit)\n", failed ? failed : ran, ran, (int)sizeof(void *) * 8);
    return failed != 0;
}
