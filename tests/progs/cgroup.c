/* cgroup: control groups (version 2): the tree, moving tasks, inheritance,
 * limits, ending a group together, events, a cgroup namespace. As root. */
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
#include <sys/statfs.h>
#include <sys/wait.h>
#include <unistd.h>

static int bad;
#define OK(c, ...) do { if (!(c)) { bad++; printf("cgroup: FAIL line %d: ", __LINE__); printf(__VA_ARGS__); printf(" (%s)\n", strerror(errno)); } } while (0)
#define T "/sys/fs/cgroup"
static char *rd(const char *p) { static char b[4][4096]; static int k; char *r = b[k++ & 3]; int f = open(p, O_RDONLY); ssize_t n = f < 0 ? -1 : read(f, r, 4095); if (f >= 0) close(f); r[n < 0 ? 0 : n] = 0; return r; }
static int wr(const char *p, const char *s) { int f = open(p, O_WRONLY); if (f < 0) return -errno; ssize_t n = write(f, s, strlen(s)); int e = errno; close(f); return n < 0 ? -e : 0; }
static int has(const char *list, int pid) { char k[32]; snprintf(k, 32, "%d\n", pid); const char *p = list; while ((p = strstr(p, k))) { if (p == list || p[-1] == '\n') return 1; p++; } return 0; }

int main(void)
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

    OK(rename(T "/t1/in", T "/t1/out") < 0, "rename");
    OK(!rmdir(T "/t1/in") && !rmdir(T "/t1"), "rmdir");
    OK(access(T "/t1", F_OK) < 0, "still there");
    OK(open("/sys/class/none", O_CREAT | O_WRONLY, 0644) < 0 && errno == EACCES, "a file was made in /sys");
    printf(bad ? "cgroup: %d failed\n" : "cgroup: all passed\n", bad);
    return !!bad;
}
