/* The numbers of /proc/sys that do something, POSIX and System V queues, and
 * memory that stays in memory. "limits: N wrong" at the end. Runs on Linux too
 * (as root). */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <mqueue.h>
#include <pthread.h>
#include <sched.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ipc.h>
#include <sys/mman.h>
#include <sys/mount.h>
#include <sys/msg.h>
#include <sys/resource.h>
#include <sys/sem.h>
#include <sys/shm.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <unistd.h>

static int wrong;
#define IS(what, got, want) do { errno = 0; long g_ = (long)(got); int e_ = errno; long w_ = (long)(want); \
    if (g_ == -1 && w_ < 0) g_ = -e_; if (g_ != w_) { wrong++; printf("WRONG %s: %ld (errno %d), expected %ld\n", what, g_, e_, w_); } else printf("ok    %s\n", what); } while (0)

static long num(const char *p) { FILE *f = fopen(p, "r"); long v = -1; if (!f) return -1; if (fscanf(f, "%ld", &v) != 1) v = -2; fclose(f); return v; }
static int set(const char *p, const char *v) { int f = open(p, O_WRONLY); if (f < 0) return -1; int r = write(f, v, strlen(v)); int e = errno; close(f); errno = e; return r == (int)strlen(v) ? 0 : -1; }
/* a line of /proc/self/status */
static long status(const char *k) { FILE *f = fopen("/proc/self/status", "r"); char l[256]; long v = -1; while (fgets(l, sizeof l, f)) if (!strncmp(l, k, strlen(k))) v = atol(l + strlen(k) + 1); fclose(f); return v; }

static volatile int told;
static void on_thread(union sigval v) { told = v.sival_int; }
static void on_signal(int s, siginfo_t *i, void *u) { (void)s; (void)u; told = i->si_code == SI_MESGQ ? i->si_value.sival_int : -1; }
static int wait_for(int v) { for (int i = 0; i < 200 && told != v; i++) usleep(10000); return told; }

static void knobs(void) {
    IS("pid_max is there", num("/proc/sys/kernel/pid_max") > 0, 1);
    long was = num("/proc/sys/vm/swappiness");
    IS("write a number", set("/proc/sys/vm/swappiness", "17\n"), 0);
    IS("read it back", num("/proc/sys/vm/swappiness"), 17);
    IS("letters", set("/proc/sys/vm/swappiness", "abc"), -EINVAL);
    IS("too much", set("/proc/sys/vm/swappiness", "100000"), -EINVAL);
    char b[32]; sprintf(b, "%ld", was); set("/proc/sys/vm/swappiness", b);
    IS("tainted", num("/proc/sys/kernel/tainted") >= 0, 1);

    int p[2]; pipe(p);
    IS("a pipe's size", fcntl(p[0], F_GETPIPE_SZ), 65536);
    IS("a smaller one", fcntl(p[1], F_SETPIPE_SZ, 5000), 8192);
    fcntl(p[1], F_SETFL, O_NONBLOCK);
    char *big = calloc(1, 1 << 17);
    IS("holds as much", write(p[1], big, 1 << 17), 8192);
    IS("no smaller than what is in it", fcntl(p[1], F_SETPIPE_SZ, 4096), -EBUSY);
    close(p[0]); close(p[1]); free(big);

    was = num("/proc/sys/vm/max_map_count");
    set("/proc/sys/vm/max_map_count", "200");
    int n = 0;
    void *at[400];
    for (; n < 400; n++) { at[n] = mmap(0, 4096, n & 1 ? PROT_READ : PROT_NONE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0); if (at[n] == MAP_FAILED) break; }
    IS("mappings have a limit", n > 100 && n < 200, 1);
    while (n--) munmap(at[n], 4096);
    sprintf(b, "%ld", was); set("/proc/sys/vm/max_map_count", b);
}

static void queues(void) {
    mq_unlink("/limits");
    struct mq_attr a = { .mq_maxmsg = 2, .mq_msgsize = 16 };
    mqd_t q = mq_open("/limits", O_RDWR | O_CREAT | O_EXCL, 0600, &a);
    IS("a queue", q >= 0, 1);
    IS("again", mq_open("/limits", O_RDWR | O_CREAT | O_EXCL, 0600, &a), -EEXIST);
    a.mq_maxmsg = 0;
    IS("no room", mq_open("/limits2", O_RDWR | O_CREAT, 0600, &a), -EINVAL);
    mkdir("/tmp/mqueue", 0755);
    IS("mount mqueue", mount("mqueue", "/tmp/mqueue", "mqueue", 0, ""), 0);
    struct stat st;
    IS("it is there by name", stat("/tmp/mqueue/limits", &st) == 0 && (st.st_mode & 0777) == 0600, 1);
    int f = creat("/tmp/mqueue/made", 0644);
    IS("made as a file", f >= 0, 1);
    close(f);
    mqd_t m = mq_open("/made", O_RDONLY);
    IS("is a queue", m >= 0, 1);
    mq_close(m);
    IS("removed as a file", unlink("/tmp/mqueue/made"), 0);
    IS("is gone", mq_open("/made", O_RDONLY), -ENOENT);

    struct sigevent e = { .sigev_notify = SIGEV_THREAD, .sigev_notify_function = on_thread, .sigev_value.sival_int = 7 };
    IS("a thread is told", mq_notify(q, &e), 0);
    struct sigevent none = { .sigev_notify = SIGEV_NONE };
    IS("one at a time", mq_notify(q, &none), -EBUSY);
    mq_send(q, "hello", 6, 3);
    IS("told", wait_for(7), 7);
    char b[64]; unsigned prio = 0;
    IS("the message", mq_receive(q, b, 64, &prio) == 6 && prio == 3 && !strcmp(b, "hello"), 1);
    struct sigaction s = { .sa_sigaction = on_signal, .sa_flags = SA_SIGINFO };
    sigaction(SIGUSR1, &s, 0);
    e = (struct sigevent){ .sigev_notify = SIGEV_SIGNAL, .sigev_signo = SIGUSR1, .sigev_value.sival_int = 9 };
    IS("a signal", mq_notify(q, &e), 0);
    mq_send(q, "x", 1, 0);
    IS("came", wait_for(9), 9);
    e.sigev_signo = 200;
    IS("no such signal", syscall(SYS_mq_notify, -1, &e), -EINVAL);
    e.sigev_signo = SIGUSR1;
    IS("no such queue", syscall(SYS_mq_notify, -1, &e), -EBADF);
    pid_t c = fork();
    if (!c) {
        if (unshare(CLONE_NEWIPC)) _exit(9);
        if (mq_open("/limits", O_RDONLY) != -1 || errno != ENOENT) _exit(1);
        if (mq_open("/inside", O_RDWR | O_CREAT, 0600, 0) == -1) _exit(2);
        _exit(0);
    }
    int w = -1; waitpid(c, &w, 0);
    IS("another namespace has its own", w, 0);
    IS("and ours does not see them", mq_open("/inside", O_RDONLY), -ENOENT);
    umount("/tmp/mqueue");
    IS("unlink", mq_unlink("/limits"), 0);
    IS("unlink again", mq_unlink("/limits"), -ENOENT);
    mq_close(q);
}

static void sysv(void) {
    int q = msgget(IPC_PRIVATE, 0600);
    struct { long t; char b[8]; } m = { 5, "five" }, r;
    IS("send", msgsnd(q, &m, 8, 0), 0);
    IS("look at it", msgrcv(q, &r, 8, 0, 040000 | IPC_NOWAIT), 8); /* MSG_COPY */
    IS("nothing there", msgrcv(q, &r, 8, 1, 040000 | IPC_NOWAIT), -ENOMSG);
    IS("it is still in", msgrcv(q, &r, 8, 0, IPC_NOWAIT) == 8 && r.t == 5, 1);
    msgctl(q, IPC_RMID, 0);
    struct msginfo i;
    IS("msginfo", msgctl(0, IPC_INFO, (void *)&i) >= 0 && i.msgmax == num("/proc/sys/kernel/msgmax"), 1);
    int s = semget(IPC_PRIVATE, 1, 0600);
    pid_t c = fork();
    if (!c) { struct sembuf o = { 0, -1, 0 }; semop(s, &o, 1); _exit(0); }
    int n = 0;
    for (int k = 0; k < 200 && !(n = semctl(s, 0, GETNCNT)); k++) usleep(10000);
    IS("one waits", n, 1);
    semctl(s, 0, SETVAL, 1);
    waitpid(c, 0, 0);
    semctl(s, 0, IPC_RMID);
    int h = shmget(IPC_PRIVATE, 8192, 0600);
    IS("lock a segment", shmctl(h, SHM_LOCK, 0), 0);
    struct shmid_ds d;
    IS("it says so", shmctl(h, IPC_STAT, &d) == 0 && (d.shm_perm.mode & 02000), 1);
    shmctl(h, IPC_RMID, 0);
}

static void locked(void) {
    long before = status("VmLck");
    size_t n = 1 << 20;
    char *p = mmap(0, n, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    long rss = status("VmRSS");
    IS("lock a megabyte", mlock(p, n), 0);
    IS("VmLck", status("VmLck") - before, 1024);
    IS("all of it is in memory", status("VmRSS") - rss >= 1000, 1);
    IS("half of it", munlock(p, n / 2), 0);
    IS("VmLck", status("VmLck") - before, 512);
    munmap(p, n);
    IS("gone with the mapping", status("VmLck") - before, 0);
    IS("not mapped", mlock(p, n), -ENOMEM);
    IS("mlockall(0)", mlockall(0), -EINVAL);
    IS("mlockall", mlockall(MCL_CURRENT | MCL_FUTURE), 0);
    p = mmap(0, n, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    unsigned char v[256] = { 0 };
    IS("new ones too", mincore(p, n, v) == 0 && (v[255] & 1), 1);
    IS("munlockall", munlockall(), 0);
    IS("VmLck", status("VmLck"), 0);
    munmap(p, n);
    pid_t c = fork();
    if (!c) {
        struct rlimit l = { 65536, 65536 };
        setrlimit(RLIMIT_MEMLOCK, &l);
        if (setuid(1000)) _exit(9);
        p = mmap(0, n, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
        if (mlock(p, 65536)) _exit(1);
        if (!mlock(p, 131072) || errno != ENOMEM) _exit(2);
        l.rlim_cur = 0;
        setrlimit(RLIMIT_MEMLOCK, &l);
        munlock(p, 65536);
        if (!mlock(p, 4096) || errno != EPERM) _exit(3);
        _exit(0);
    }
    int w = -1; waitpid(c, &w, 0);
    IS("a user's limit", w, 0);
    IS("the peak", status("VmHWM") >= status("VmRSS") && status("VmPeak") >= status("VmSize"), 1);
}

int main(void) { knobs(); queues(); sysv(); locked(); printf("limits: %d wrong\n", wrong); return wrong != 0; }
