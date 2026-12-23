/* eatmem: take and touch memory until killed; eatmem fork: with children;
 * eatmem file: fill /tmp instead (must end with ENOSPC, not with a kill).
 * tests/qemu/oom.txt */
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/wait.h>
#include <unistd.h>
static void eat(void) {
    for (size_t n = 0;; n += 4) {
        char *p = mmap(0, 4 << 20, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
        if (p == MAP_FAILED) { printf("mmap: %s after %zu MiB\n", strerror(errno), n); exit(3); }
        memset(p, 0x5a, 4 << 20);
    }
}
static int run(int kids) {
    int st, killed = 0;
    for (int i = 0; i < kids; i++) if (!fork()) eat();
    while (wait(&st) > 0) if ((WIFSIGNALED(st) && WTERMSIG(st) == 9) || (WIFEXITED(st) && WEXITSTATUS(st) == 3)) killed++;
    return killed == kids;
}
int main(int c, char **v) {
    if (c > 1 && !strcmp(v[1], "file")) {
        static char b[1 << 20]; long n = 0, first = 0; int rounds = 0;
    again:
        n = 0;
        int fd = open("/tmp/fill", O_CREAT | O_WRONLY | O_TRUNC, 0600);
        while (write(fd, b, sizeof b) == (long)sizeof b) n++;
        int e = errno; close(fd); unlink("/tmp/fill");
        if (!first) first = n;
        else if (n < first - first / 20) { printf("FILE-BAD memory lost: %ld MiB, then %ld\n", first, n); return 1; }
        if (e == ENOSPC && ++rounds < 5) goto again;
        printf(e == ENOSPC ? "FILE-OK %ld MiB\n" : "FILE-BAD %ld MiB, errno %d\n", n, e);
        return e != ENOSPC;
    }
    int ok = c > 1 ? run(4) : run(1);
    for (int i = 0; ok && i < 3; i++) ok = run(1);   /* the memory came back */
    puts(ok ? "EAT-OK" : "EAT-BAD");
    return !ok;
}
