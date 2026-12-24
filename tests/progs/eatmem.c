/* eatmem: take and touch memory until killed; eatmem fork: with children;
 * eatmem file: fill /tmp instead (must end with ENOSPC, not with a kill);
 * eatmem press FILE: children that read FILE into fresh memory with system
 * calls and through mappings until memory is gone: they may only be killed,
 * never see an error, a wrong byte or a signal of another kind.
 * eatmem one: programs of many threads that keep a little memory beside one
 * that takes all: only that one may end, five times in a row.
 * tests/qemu/oom.txt */
#include <errno.h>
#include <fcntl.h>
#include <pthread.h>
#include <signal.h>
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
static void *sleeper(void *a) { (void)a; for (;;) { char b[4096]; memset(b, 1, sizeof b); usleep(60000); } }
/* a program like a browser's: threads that wake up now and then */
static void crowd(int mib) {
    pthread_t t;
    for (int i = 0; i < 12; i++) pthread_create(&t, 0, sleeper, 0);
    for (int i = 0; !mib || i < mib; i++) {
        char *p = mmap(0, 1 << 20, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
        if (p == MAP_FAILED) exit(3);
        memset(p, 0x5a, 1 << 20);
    }
    for (;;) pause();
}
static int one(void) {
    pid_t kept[6]; int st, bad = 0;
    for (int i = 0; i < 6; i++) if (!(kept[i] = fork())) crowd(12);
    sleep(2);
    for (int n = 0; n < 5; n++) {
        pid_t hog = fork();
        if (!hog) crowd(0);
        pid_t p = wait(&st);
        if (p != hog || !WIFSIGNALED(st) || WTERMSIG(st) != 9) { bad++; printf("round %d: another program ended (%#x)\n", n, st); break; }
    }
    usleep(300000);
    while (waitpid(-1, &st, WNOHANG) > 0) bad++;
    for (int i = 0; i < 6; i++) kill(kept[i], 9);
    while (wait(&st) > 0) ;
    printf(bad ? "ONE-BAD %d\n" : "ONE-OK\n", bad);
    return bad;
}
static void press(const char *path, int me) {
    int fd = open(path, O_RDONLY);
    off_t size = lseek(fd, 0, SEEK_END);
    static unsigned char want[1 << 20];
    size_t part = size < (off_t)sizeof want ? size : sizeof want;
    if (pread(fd, want, part, 0) != (ssize_t)part) exit(4);
    for (unsigned n = me;; n++) {
        unsigned char *p = mmap(0, part, PROT_READ | PROT_WRITE, MAP_PRIVATE | (n % 3 ? MAP_ANONYMOUS : 0), n % 3 ? -1 : fd, 0);
        if (p == MAP_FAILED) exit(5);
        if (n % 3) { ssize_t k = pread(fd, p, part, 0); if (k != (ssize_t)part) { printf("read: %zd %s\n", k, strerror(errno)); exit(6); } }
        else for (size_t i = 0; i < part; i += 4096) p[i] ^= 0;     /* a copy of each page */
        if (memcmp(p, want, part)) { puts("wrong bytes"); exit(7); }
        if (n % 3 == 2) {                                           /* the program's own pages again */
            unsigned char *q = mmap(0, part, PROT_READ, MAP_PRIVATE, fd, 0);
            if (memcmp(q, want, part)) { puts("wrong page"); exit(8); }
            munmap(q, part);
        }
    }
}
int main(int c, char **v) {
    if (c > 1 && !strcmp(v[1], "one")) return one();
    if (c > 2 && !strcmp(v[1], "press")) {
        int st, bad = 0;
        for (int i = 0; i < 6; i++) if (!fork()) press(v[2], i);
        while (wait(&st) > 0) if (!WIFSIGNALED(st) || WTERMSIG(st) != 9) { bad++; printf("ended with %#x\n", st); }
        puts(bad ? "PRESS-BAD" : "PRESS-OK");
        return bad;
    }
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
