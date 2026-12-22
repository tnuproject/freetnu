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

int main(void) {
    signal(SIGPIPE, SIG_IGN);
    pipe_writes();
    printf(failed ? "STEAMREG-FAILED %d of %d (%d-bit)\n" : "STEAMREG-OK %d/%d (%d-bit)\n", failed ? failed : ran, ran, (int)sizeof(void *) * 8);
    return failed != 0;
}
