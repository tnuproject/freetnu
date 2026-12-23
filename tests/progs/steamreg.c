/* What Wine, the Steam client and Proton rely on, one check per kernel fix
 * made for them. Prints "ok"/"FAIL" per check and "STEAMREG-OK n/n".
 * Built for x86_64 and i386 by tests/progs/build.sh; tests/qemu/steamreg.txt runs it. */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <pthread.h>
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

int main(void) {
    signal(SIGPIPE, SIG_IGN);
    pipe_writes();
    heap_of_threads();
    link_by_fd();
    printf(failed ? "STEAMREG-FAILED %d of %d (%d-bit)\n" : "STEAMREG-OK %d/%d (%d-bit)\n", failed ? failed : ran, ran, (int)sizeof(void *) * 8);
    return failed != 0;
}
