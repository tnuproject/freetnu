/* cgroup: control groups (version 2): the tree, moving tasks, inheritance,
 * limits, ending a group together, events, a cgroup namespace. As root.
 * With a directory on a disk: file data and the limit of disk traffic too. */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <sched.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/inotify.h>
#include <sys/stat.h>
#include <sys/mman.h>
#include <sys/statfs.h>
#include <sys/sysmacros.h>
#include <time.h>
#include <sys/wait.h>
#include <unistd.h>

static int bad;
#define OK(c, ...) do { if (!(c)) { bad++; printf("cgroup: FAIL line %d: ", __LINE__); printf(__VA_ARGS__); printf(" (%s)\n", strerror(errno)); } } while (0)
#define T "/sys/fs/cgroup"
static char *rd(const char *p) { static char b[4][4096]; static int k; char *r = b[k++ & 3]; int f = open(p, O_RDONLY); ssize_t n = f < 0 ? -1 : read(f, r, 4095); if (f >= 0) close(f); r[n < 0 ? 0 : n] = 0; return r; }
static int wr(const char *p, const char *s) { int f = open(p, O_WRONLY); if (f < 0) return -errno; ssize_t n = write(f, s, strlen(s)); int e = errno; close(f); return n < 0 ? -e : 0; }
static int has(const char *list, int pid) { char k[32]; snprintf(k, 32, "%d\n", pid); const char *p = list; while ((p = strstr(p, k))) { if (p == list || p[-1] == '\n') return 1; p++; } return 0; }

int main(int argc, char **argv)
{
    struct statfs s;
    OK(!statfs(T, &s) && s.f_type == 0x63677270, "magic %lx", (long)s.f_type);
    OK(strstr(rd("/proc/filesystems"), "cgroup2"), "filesystems");
    OK(!strcmp(rd("/proc/self/cgroup"), "0::/\n"), "own group %s", rd("/proc/self/cgroup"));
    OK(strstr(rd("/proc/self/mountinfo"), "/sys/fs/cgroup"), "mountinfo");
    OK(has(rd(T "/cgroup.procs"), getpid()), "not in the top group");
    OK(open(T "/x", O_CREAT | O_WRONLY, 0644) < 0 && errno == EACCES, "a file was made");
    OK(!mkdir(T "/t1", 0755) && !mkdir(T "/t1/in", 0755), "mkdir");
    OK(mkdir(T "/t1", 0755) < 0 && errno == EEXIST, "mkdir twice");
    OK(rmdir(T "/t1") < 0 && errno == EBUSY, "rmdir with a group below");
    OK(strstr(rd(T "/t1/cgroup.controllers"), "pids"), "controllers");
    OK(!strcmp(rd(T "/t1/in/cgroup.controllers"), "\n"), "controllers below");
    OK(!wr(T "/t1/cgroup.subtree_control", "+pids") && strstr(rd(T "/t1/in/cgroup.controllers"), "pids"), "subtree_control");
    OK(wr(T "/t1/cgroup.subtree_control", "+nothing") == -ENOENT, "unknown controller");
    OK(strstr(rd(T "/t1/cgroup.events"), "populated 0"), "events");

    int in = inotify_init1(IN_NONBLOCK);
    OK(inotify_add_watch(in, T "/t1/cgroup.events", IN_MODIFY) >= 0, "inotify");
    int go[2]; pipe(go);
    pid_t c = fork();
    if (!c) {
        char b; close(go[1]); read(go[0], &b, 1);
        /* born in the group of the parent */
        for (int i = 0; i < 3; i++) if (!fork()) { pause(); _exit(0); }
        for (;;) pause();
    }
    char pid[16]; snprintf(pid, 16, "%d", c);
    OK(!wr(T "/t1/in/cgroup.procs", pid), "moving a task");
    char p[64]; snprintf(p, 64, "/proc/%d/cgroup", c);
    OK(!strcmp(rd(p), "0::/t1/in\n"), "its group %s", rd(p));
    OK(strstr(rd(T "/t1/cgroup.events"), "populated 1"), "populated above");
    OK(!has(rd(T "/cgroup.procs"), c) && has(rd(T "/t1/in/cgroup.procs"), c), "lists");
    OK(rmdir(T "/t1/in") < 0 && errno == EBUSY, "rmdir of a group with tasks");
    write(go[1], "x", 1); usleep(300000);
    OK(atoi(rd(T "/t1/pids.current")) == 4, "pids.current %s", rd(T "/t1/pids.current"));
    char ev[512]; while (read(in, ev, sizeof ev) > 0) ;
    OK(!wr(T "/t1/cgroup.kill", "1"), "cgroup.kill");
    struct pollfd f = { in, POLLIN, 0 };
    OK(poll(&f, 1, 3000) == 1, "no event when the group emptied");
    int st = 0; waitpid(c, &st, 0);
    OK(WIFSIGNALED(st) && WTERMSIG(st) == SIGKILL, "status %x", st);
    usleep(100000);
    OK(strstr(rd(T "/t1/cgroup.events"), "populated 0"), "still populated");
    OK(strstr(rd(T "/t1/cpu.stat"), "usage_usec "), "cpu.stat");

    /* a limit */
    OK(!wr(T "/t1/pids.max", "3") && !strcmp(rd(T "/t1/pids.max"), "3\n"), "pids.max");
    c = fork();
    if (!c) {
        wr(T "/t1/cgroup.procs", "0");
        int n = 0; pid_t k[8];
        while (n < 8 && (k[n] = fork()) >= 0) { if (!k[n]) { pause(); _exit(0); } n++; }
        int e = errno;
        for (int i = 0; i < n; i++) kill(k[i], SIGKILL), waitpid(k[i], 0, 0);
        _exit(n == 2 && e == EAGAIN ? 0 : 10 + n);
    }
    waitpid(c, &st, 0);
    OK(WIFEXITED(st) && !WEXITSTATUS(st), "limit: %x", st);
    OK(strstr(rd(T "/t1/pids.events"), "max 1"), "pids.events %s", rd(T "/t1/pids.events"));

    /* a namespace: its own group is the top */
    c = fork();
    if (!c) {
        wr(T "/t1/in/cgroup.procs", "0");
        if (unshare(CLONE_NEWCGROUP)) _exit(1);
        if (strcmp(rd("/proc/self/cgroup"), "0::/\n")) _exit(2);
        if (strcmp(rd("/proc/1/cgroup"), "0::/../..\n")) _exit(3);
        _exit(0);
    }
    waitpid(c, &st, 0);
    OK(WIFEXITED(st) && !WEXITSTATUS(st), "namespace: %x", st);

    /* an ordinary user: only in what was given to them */
    c = fork();
    if (!c) {
        if (setgid(1000) || setuid(1000)) _exit(1);
        if (wr(T "/t1/in/cgroup.procs", "0") != -EACCES) _exit(2);
        if (!mkdir(T "/mine", 0755)) _exit(3);
        _exit(0);
    }
    waitpid(c, &st, 0);
    OK(WIFEXITED(st) && !WEXITSTATUS(st), "user: %x", st);

    /* a group in which everybody may make their own: a user limits their
     * programs there, and nobody else's */
    OK(!mkdir(T "/all", 0755) && !chmod(T "/all", 01777) && !wr(T "/all/cgroup.subtree_control", "+memory +pids +cpu +io"), "a group for all");
    c = fork();
    if (!c) {
        if (setgid(1000) || setuid(1000)) _exit(1);
        if (mkdir(T "/all/u", 0755)) _exit(2);
        if (wr(T "/all/u/memory.max", "32M") || wr(T "/all/u/memory.oom.group", "1") || wr(T "/all/u/pids.max", "20") || wr(T "/all/u/cpu.max", "50000 100000")) _exit(3);
        if (wr(T "/all/memory.max", "32M") != -EACCES || wr(T "/all/cgroup.procs", "0") != -EACCES) _exit(4);
        pid_t k = fork();
        if (!k) {
            if (wr(T "/all/u/cgroup.procs", "0")) _exit(5);
            if (strcmp(rd("/proc/self/cgroup"), "0::/all/u\n")) _exit(6);
            /* shared memory is memory too */
            int m = memfd_create("m", 0); char b[65536]; memset(b, 1, sizeof b);
            for (int i = 0; i < 1024; i++) if (write(m, b, sizeof b) != sizeof b) _exit(7);
            _exit(8);
        }
        int s2; waitpid(k, &s2, 0);
        if (WIFEXITED(s2)) _exit(10 + WEXITSTATUS(s2));
        if (WTERMSIG(s2) != SIGKILL) _exit(9);
        if (!strstr(rd(T "/all/u/memory.events"), "oom_kill 1")) _exit(20);
        if (atol(rd(T "/all/u/memory.current")) != 0) _exit(21);
        _exit(rmdir(T "/all/u") ? 22 : 0);
    }
    waitpid(c, &st, 0);
    OK(WIFEXITED(st) && !WEXITSTATUS(st), "limits of a user: %x", st);
    OK(!rmdir(T "/all"), "rmdir");

    /* data of files on a disk: it counts, and goes before a program does */
    if (argc > 1) {
        char f[256], dev[32]; snprintf(f, sizeof f, "%s/cgroup.dat", argv[1]);
        struct stat fs; stat(argv[1], &fs);
        OK(!mkdir(T "/d", 0755) && !wr(T "/d/memory.max", "32M"), "a group");
        OK(major(fs.st_dev) > 1, "no number of a disk: %u:%u", major(fs.st_dev), minor(fs.st_dev));
        snprintf(dev, sizeof dev, "%u:%u rbps=max wbps=20000000", major(fs.st_dev), minor(fs.st_dev));
        c = fork();
        if (!c) {
            static char b[1 << 20]; memset(b, 7, sizeof b);
            if (wr(T "/d/cgroup.procs", "0")) _exit(1);
            int h = open(f, O_CREAT | O_TRUNC | O_RDWR, 0600);
            for (int i = 0; i < 100; i++) if (write(h, b, sizeof b) != sizeof b) _exit(2);
            if (fsync(h)) _exit(3);
            long now = atol(rd(T "/d/memory.current"));
            if (now > 34 << 20 || now < 4 << 20) { printf("cgroup: now %ld\n", now); _exit(4); }
            if (!strstr(rd(T "/d/io.stat"), "wbytes=104857600")) { printf("cgroup: %s", rd(T "/d/io.stat")); _exit(5); }
            if (wr(T "/d/io.max", dev)) _exit(6);
            struct timespec a, z; clock_gettime(CLOCK_MONOTONIC, &a);
            lseek(h, 0, SEEK_SET);
            for (int i = 0; i < 40; i++) if (write(h, b, sizeof b) != sizeof b) _exit(7);
            clock_gettime(CLOCK_MONOTONIC, &z);
            double s = z.tv_sec - a.tv_sec + (z.tv_nsec - a.tv_nsec) / 1e9;
            printf("cgroup: 40 MiB at 20 MB/s took %.2f s\n", s);
            if (s < 1.8 || s > 3.5) _exit(8);
            close(h); unlink(f); _exit(0);
        }
        waitpid(c, &st, 0);
        OK(WIFEXITED(st) && !WEXITSTATUS(st), "disk: %x", st);
        OK(strstr(rd(T "/d/memory.events"), "oom_kill 0"), "ended: %s", rd(T "/d/memory.events"));
        OK(!rmdir(T "/d"), "rmdir");
    }

    OK(rename(T "/t1/in", T "/t1/out") < 0, "rename");
    OK(!rmdir(T "/t1/in") && !rmdir(T "/t1"), "rmdir");
    OK(access(T "/t1", F_OK) < 0, "still there");
    OK(open("/sys/class/none", O_CREAT | O_WRONLY, 0644) < 0 && errno == EACCES, "a file was made in /sys");
    printf(bad ? "cgroup: %d failed\n" : "cgroup: all passed\n", bad);
    return !!bad;
}
