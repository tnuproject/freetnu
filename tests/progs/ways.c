// Known ways (kernel/src/swift/ways.rs): what a processor remembers of a path
// is forgotten the moment somebody changes something on it, on whatever
// processor. Every processor learns the paths, one of them changes something,
// and all have to see it at once: the same as the long way says (a path of more
// than 384 letters takes that).
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <pthread.h>
#include <sched.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mount.h>
#include <sys/stat.h>
#include <sys/mman.h>
#include <sys/wait.h>
#include <sys/xattr.h>
#include <unistd.h>
#define D "/tmp/wy"
static int wrong, cpus; static const char *now = "";
static const char *paths[] = { D "/a/b/f", D "/a/b", D "/a/l", D "/a/b/g", D "/a/ld/f", D "/m/x", D "/a/b/../b/f", D "/a/none", D "/a/b/h", D };
#define N (int)(sizeof paths / sizeof *paths)
static void say(const char *w, const char *p, int c) { if (__atomic_add_fetch(&wrong, 1, __ATOMIC_SEQ_CST) < 40) { printf("WRONG %s: %s of %s on processor %d\n", now, w, p, c); fflush(stdout); } }
static void far(char *o, const char *p) { strcpy(o, ""); for (int i = 0; i < 200; i++) strcat(o, "/."); strcat(o, p); }
static void on(int c) { cpu_set_t s; CPU_ZERO(&s); CPU_SET(c, &s); sched_setaffinity(0, sizeof s, &s); }
static void look(int c) {
    char l[700];
    for (int i = 0; i < N; i++) {
        struct stat a, b; memset(&a, 0, sizeof a); memset(&b, 0, sizeof b);
        far(l, paths[i]);
        int x = stat(paths[i], &a), e = errno, y = stat(l, &b), g = errno;
        if (x != y || x && e != g || !x && memcmp(&a, &b, sizeof a)) say("stat", paths[i], c);
        x = lstat(paths[i], &a), e = errno, y = lstat(l, &b), g = errno;
        if (x != y || x && e != g || !x && memcmp(&a, &b, sizeof a)) say("lstat", paths[i], c);
        x = open(paths[i], O_RDONLY | O_CLOEXEC), e = errno; y = open(l, O_RDONLY | O_CLOEXEC), g = errno;
        if ((x < 0) != (y < 0) || x < 0 && e != g) say("open", paths[i], c);
        else if (x >= 0) {
            fstat(x, &a); fstat(y, &b); if (a.st_ino != b.st_ino || a.st_dev != b.st_dev) say("the open file", paths[i], c);
            char p[64], n[700] = "", m[700] = ""; snprintf(p, 64, "/proc/self/fd/%d", x); readlink(p, n, 699); snprintf(p, 64, "/proc/self/fd/%d", y); readlink(p, m, 699);
            if (strcmp(n, m)) say("the name", paths[i], c);
        }
        if (x >= 0) close(x);
        if (y >= 0) close(y);
    }
}
static pthread_barrier_t bar; static int over;
static void *sees(void *x) {
    int c = (long)x; on(c);
    for (;;) {
        pthread_barrier_wait(&bar); if (over) return 0;
        struct stat s; for (int k = 0; k < 6; k++) for (int i = 0; i < N; i++) { stat(paths[i], &s); lstat(paths[i], &s); close(open(paths[i], O_RDONLY | O_CLOEXEC)); }
        pthread_barrier_wait(&bar);  // all know the paths
        pthread_barrier_wait(&bar);  // it is changed
        look(c);
        pthread_barrier_wait(&bar);
    }
}
static void put(const char *p, const char *t) { int f = open(p, O_WRONLY | O_CREAT | O_TRUNC, 0644); if (write(f, t, strlen(t)) < 0) {} close(f); }
static int fd = -1; static char *map;
#define STEPS 34
static const char *step(int k) {
    switch (k) {
    case 0: put(D "/a/b/f", "longer than it was"); return "written anew";
    case 1: fd = open(D "/a/b/f", O_RDWR | O_APPEND); if (write(fd, "more", 4) < 0) {} return "appended to";
    case 2: if (ftruncate(fd, 9000)) {} return "made longer";
    case 3: map = mmap(0, 9000, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0); map[5000] = 1; msync(map, 9000, MS_SYNC); return "written through a mapping";
    case 4: munmap(map, 9000); if (fallocate(fd, 0, 0, 100000)) {} close(fd); return "given room";
    case 5: chmod(D "/a/b/f", 0600); return "chmod";
    case 6: if (chown(D "/a/b/f", 5, 6)) {} return "chown";
    case 7: { struct timespec t[2] = { { 5, 6 }, { 7, 8 } }; utimensat(AT_FDCWD, D "/a/b/f", t, 0); return "utimensat"; }
    case 8: chmod(D "/a/b/f", 0644); return "chmod back";
    case 9: link(D "/a/b/f", D "/a/b/g"); return "link";
    case 10: unlink(D "/a/b/f"); return "unlink";
    case 11: rename(D "/a/b/g", D "/a/b/f"); return "rename";
    case 12: put(D "/a/b/n", "new"); rename(D "/a/b/n", D "/a/b/f"); return "replaced by rename";
    case 13: unlink(D "/a/l"); symlink("b/h", D "/a/l"); return "a link leads elsewhere";
    case 14: put(D "/a/b/h", "here"); return "what the link names is made";
    case 15: rename(D "/a/b", D "/a/c"); return "the directory moves";
    case 16: mkdir(D "/a/b", 0755); return "another directory of that name";
    case 17: put(D "/a/b/f", "other"); return "a file in it";
    case 18: rmdir(D "/a/c"); unlink(D "/a/b/f"); rmdir(D "/a/b"); return "rmdir";
    case 19: rename(D "/a/c", D "/a/b"); return "the directory comes back";
    case 20: chmod(D "/a/b", 0700); return "a directory for its owner only";
    case 21: chmod(D "/a/b", 0755); return "and for all again";
    case 22: if (mount("tmpfs", D "/m", "tmpfs", 0, "")) say("mount", D "/m", 0); return "mount";
    case 23: put(D "/m/x", "on it"); return "a file on the mount";
    case 24: if (mount("tmpfs", D "/a/b", "tmpfs", 0, "")) say("mount", D "/a/b", 0); return "mount over a directory in use";
    case 25: if (umount(D "/a/b")) say("umount", D "/a/b", 0); return "umount";
    case 26: if (umount(D "/m")) say("umount", D "/m", 0); return "umount of the other";
    case 27: if (mount(D "/a", D "/m", 0, MS_BIND, 0)) say("bind", D "/m", 0); return "bind";
    case 28: put(D "/a/x", "through both"); return "a file seen through a bind";
    case 29: unlink(D "/a/x"); return "and gone";
    case 30: if (umount(D "/m")) say("umount", D "/m", 0); return "umount of the bind";
    case 31: unlink(D "/a/none"); put(D "/a/none", "it is there now"); return "what was not there is";
    case 32: unlink(D "/a/none"); return "and is not any more";
    case 33: if (setxattr(D "/a/b/f", "user.x", "1", 1, 0)) {} return "an attribute";
    }
    return "";
}
// others with fewer rights: what root has looked at is not for them
static void rights(void) {
    now = "rights"; chmod(D "/a/b", 0700); chmod(D "/a/b/f", 0644);
    for (int c = 0; c < cpus; c++) {
        on(c); struct stat s; for (int k = 0; k < 6; k++) { stat(D "/a/b/f", &s); close(open(D "/a/b/f", O_RDONLY)); }
        if (!fork()) { if (setgid(1000) || setuid(1000)) _exit(2); int bad = !stat(D "/a/b/f", &s) || errno != EACCES; int f = open(D "/a/b/f", O_RDONLY); bad |= f >= 0 || errno != EACCES; _exit(bad); }
        int st; wait(&st); if (st) say("another user", D "/a/b/f", c);
        chmod(D "/a/b", 0755); chmod(D "/a/b/f", 0600);
        for (int k = 0; k < 6; k++) { stat(D "/a/b/f", &s); close(open(D "/a/b/f", O_RDONLY)); }
        if (!fork()) { if (setgid(1000) || setuid(1000)) _exit(2); int bad = stat(D "/a/b/f", &s) != 0; int f = open(D "/a/b/f", O_RDONLY); bad |= f >= 0 || errno != EACCES; _exit(bad); }
        wait(&st); if (st) say("a file of root's", D "/a/b/f", c);
        chmod(D "/a/b", 0700); chmod(D "/a/b/f", 0644);
    }
    chmod(D "/a/b", 0755);
}
int main(int n, char **v) {
    int rounds = n > 1 ? atoi(v[1]) : 20; cpus = sysconf(_SC_NPROCESSORS_ONLN);
    if (system("umount " D "/m " D "/a/b 2>/dev/null; rm -rf " D "; mkdir -p " D "/a/b " D "/m")) {}
    put(D "/a/b/f", "one"); symlink("b/f", D "/a/l"); symlink("b", D "/a/ld");
    pthread_t t[64]; pthread_barrier_init(&bar, 0, cpus + 1);
    for (long i = 0; i < cpus; i++) pthread_create(&t[i], 0, sees, (void *)i);
    for (int r = 0; r < rounds; r++) {
        on(r % cpus);
        for (int k = 0; k < STEPS; k++) {
            pthread_barrier_wait(&bar); pthread_barrier_wait(&bar);
            now = step(k);
            pthread_barrier_wait(&bar); pthread_barrier_wait(&bar);
        }
        if (system("rm -rf " D "/a; mkdir -p " D "/a/b")) {}
        put(D "/a/b/f", "one"); symlink("b/f", D "/a/l"); symlink("b", D "/a/ld");
    }
    over = 1; pthread_barrier_wait(&bar); for (int i = 0; i < cpus; i++) pthread_join(t[i], 0);
    rights();
    printf("ways: %d wrong\n", wrong);
    return wrong != 0;
}
