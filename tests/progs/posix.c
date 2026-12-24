/* Signals, job control, timers, futexes, locks, message queues, pidfds,
 * seccomp and the smaller calls. Run as root:  posix [CASE...] */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <linux/filter.h>
#include <linux/seccomp.h>
#include <poll.h>
#include <pthread.h>
#include <sched.h>
#include <signal.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/file.h>
#include <sys/ioctl.h>
#include <sys/ipc.h>
#include <sys/mman.h>
#include <sys/msg.h>
#include <sys/prctl.h>
#include <sys/ptrace.h>
#include <sys/user.h>
#include <sys/resource.h>
#include <sys/signalfd.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/time.h>
#include <sys/timex.h>
#include <sys/uio.h>
#include <sys/wait.h>
#include <termios.h>
#include <time.h>
#include <unistd.h>
#define CHECK(c) do { if (!(c)) { printf("  line %d: %s (errno %d)\n", __LINE__, #c, errno); fflush(stdout); _exit(1); } } while (0)
#define IS64 (sizeof(void *) == 8)
static void ms(int n) { struct timespec t = { n / 1000, n % 1000 * 1000000L }; while (nanosleep(&t, &t)) ; }
static long long now(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec * 1000LL + t.tv_nsec / 1000000; }
static volatile sig_atomic_t hits; static siginfo_t last; static int order[64];
static void on(int s, siginfo_t *i, void *u) { (void)s; (void)u; last = *i; if (hits < 64) order[hits] = i->si_value.sival_int; hits++; }
static void catch(int s, int flags) { struct sigaction a = { .sa_sigaction = on, .sa_flags = SA_SIGINFO | flags }; CHECK(!sigaction(s, &a, 0)); hits = 0; }

static void t_siginfo(void) {
    sigset_t b; union sigval v; int st;
    catch(SIGRTMIN + 1, 0); sigemptyset(&b); sigaddset(&b, SIGRTMIN + 1); sigprocmask(SIG_BLOCK, &b, 0);
    for (int i = 0; i < 5; i++) { v.sival_int = 10 + i; CHECK(!sigqueue(getpid(), SIGRTMIN + 1, v)); }
    CHECK(hits == 0); sigprocmask(SIG_UNBLOCK, &b, 0);
    CHECK(hits == 5); for (int i = 0; i < 5; i++) CHECK(order[i] == 10 + i);
    CHECK(last.si_code == SI_QUEUE && last.si_pid == getpid());
    catch(SIGCHLD, SA_RESTART); pid_t p = fork(); if (!p) _exit(7);
    CHECK(waitpid(p, &st, 0) == p); CHECK(hits == 1 && last.si_code == CLD_EXITED && last.si_status == 7 && last.si_pid == p);
    /* a signalfd says who sent it */
    sigemptyset(&b); sigaddset(&b, SIGUSR1); sigprocmask(SIG_BLOCK, &b, 0);
    int f = signalfd(-1, &b, SFD_CLOEXEC); struct signalfd_siginfo si; CHECK(f >= 0);
    v.sival_int = 77; CHECK(!sigqueue(getpid(), SIGUSR1, v)); CHECK(read(f, &si, sizeof si) == sizeof si);
    CHECK(si.ssi_signo == SIGUSR1 && si.ssi_pid == (unsigned)getpid() && si.ssi_int == 77);
    struct timespec z = { 0, 20000000 }; long long t = now(); CHECK(sigtimedwait(&b, 0, &z) == -1 && errno == EAGAIN && now() - t >= 19);
    signal(SIGCHLD, SIG_IGN); p = fork(); if (!p) _exit(0); CHECK(waitpid(p, &st, 0) == -1 && errno == ECHILD);
}
static void t_stop(void) {
    int st; siginfo_t i; pid_t p = fork(); if (!p) for (;;) pause();
    CHECK(!kill(p, SIGSTOP)); CHECK(waitpid(p, &st, WUNTRACED) == p && WIFSTOPPED(st) && WSTOPSIG(st) == SIGSTOP);
    CHECK(waitpid(p, &st, WUNTRACED | WNOHANG) == 0);
    char n[64], b[512]; snprintf(n, sizeof n, "/proc/%d/stat", p); int f = open(n, O_RDONLY); int k = read(f, b, 511); b[k > 0 ? k : 0] = 0; close(f); CHECK(strstr(b, ") T "));
    CHECK(!kill(p, SIGCONT)); CHECK(waitpid(p, &st, WCONTINUED) == p && WIFCONTINUED(st));
    CHECK(!kill(p, SIGTSTP)); CHECK(!waitid(P_PID, p, &i, WSTOPPED | WNOWAIT) && i.si_code == CLD_STOPPED && i.si_status == SIGTSTP);
    CHECK(!waitid(P_PID, p, &i, WSTOPPED)); CHECK(!kill(p, SIGKILL)); CHECK(waitpid(p, &st, 0) == p && WTERMSIG(st) == SIGKILL);
}
/* a background process that reads its terminal is stopped; so is one that changes it */
static void t_tty(void) {
    int m = posix_openpt(O_RDWR | O_NOCTTY), st; CHECK(m >= 0 && !grantpt(m) && !unlockpt(m)); char *name = ptsname(m); CHECK(name);
    pid_t s = fork();
    if (!s) {
        CHECK(setsid() > 0); int t = open(name, O_RDWR); CHECK(t >= 0); ioctl(t, TIOCSCTTY, 0); CHECK(tcgetpgrp(t) == getpgrp());
        signal(SIGTTOU, SIG_IGN);
        pid_t p = fork(); char c;
        if (!p) { signal(SIGTTOU, SIG_DFL); setpgid(0, 0); ms(50); CHECK(read(t, &c, 1) == 1 && c == 'x'); struct termios a; tcgetattr(t, &a); CHECK(!tcsetattr(t, TCSANOW, &a)); _exit(5); }
        setpgid(p, p);
        CHECK(waitpid(p, &st, WUNTRACED) == p && WIFSTOPPED(st) && WSTOPSIG(st) == SIGTTIN);
        CHECK(!tcsetpgrp(t, p) && !kill(-p, SIGCONT)); CHECK(write(m, "x\n", 2) == 2);
        CHECK(waitpid(p, &st, 0) == p && WIFEXITED(st) && WEXITSTATUS(st) == 5);
        CHECK(!tcsetpgrp(t, getpgrp()));
        p = fork(); if (!p) { signal(SIGTTOU, SIG_DFL); setpgid(0, 0); struct termios a; tcgetattr(t, &a); tcsetattr(t, TCSANOW, &a); _exit(6); }
        setpgid(p, p); CHECK(waitpid(p, &st, WUNTRACED) == p && WIFSTOPPED(st) && WSTOPSIG(st) == SIGTTOU);
        /* ^Z */
        CHECK(!tcsetpgrp(t, p) && !kill(-p, SIGCONT) && waitpid(p, &st, 0) == p && WEXITSTATUS(st) == 6);
        p = fork(); if (!p) { setpgid(0, 0); for (;;) pause(); }
        setpgid(p, p); CHECK(!tcsetpgrp(t, p)); ms(20); CHECK(write(m, "\032", 1) == 1);
        CHECK(waitpid(p, &st, WUNTRACED) == p && WIFSTOPPED(st) && WSTOPSIG(st) == SIGTSTP); kill(p, SIGKILL); waitpid(p, 0, 0);
        _exit(0);
    }
    CHECK(waitpid(s, &st, 0) == s && st == 0);
}
static void t_timers(void) {
    timer_t t; struct sigevent e = { .sigev_notify = SIGEV_SIGNAL, .sigev_signo = SIGRTMIN + 2, .sigev_value.sival_int = 42 };
    catch(SIGRTMIN + 2, 0); CHECK(!timer_create(CLOCK_MONOTONIC, &e, &t));
    struct itimerspec s = { { 0, 20000000 }, { 0, 20000000 } }, g; long long a = now(); CHECK(!timer_settime(t, 0, &s, 0));
    while (hits < 5 && now() - a < 3000) pause(); CHECK(hits >= 5 && now() - a >= 95); CHECK(last.si_code == SI_TIMER && last.si_value.sival_int == 42);
    CHECK(!timer_gettime(t, &g) && g.it_interval.tv_nsec == 20000000); CHECK(!timer_delete(t)); hits = 0; ms(60); CHECK(hits == 0);
    CHECK(timer_gettime(t, &g) == -1);
    catch(SIGALRM, 0); struct itimerval v = { { 0, 30000 }, { 0, 30000 } }; CHECK(!setitimer(ITIMER_REAL, &v, 0));
    a = now(); while (hits < 3 && now() - a < 2000) pause(); CHECK(hits >= 3); memset(&v, 0, sizeof v); setitimer(ITIMER_REAL, &v, 0);
    catch(SIGVTALRM, 0); v.it_value.tv_usec = 50000; CHECK(!setitimer(ITIMER_VIRTUAL, &v, 0)); ms(80); CHECK(hits == 0); a = now(); while (!hits && now() - a < 3000) { } CHECK(hits == 1);
    alarm(5); CHECK(alarm(0) == 5);
    struct timespec c; CHECK(!clock_gettime(CLOCK_PROCESS_CPUTIME_ID, &c) && (c.tv_sec || c.tv_nsec > 20000000));
    struct rusage r; CHECK(!getrusage(RUSAGE_SELF, &r) && (r.ru_utime.tv_sec || r.ru_utime.tv_usec + r.ru_stime.tv_usec > 20000));
}
static pthread_mutex_t *rob;
static void *die(void *a) { (void)a; pthread_mutex_lock(rob); return 0; }
struct waitv { uint64_t val, uaddr; uint32_t flags, pad; };
static uint32_t words[3];
static void *wakes(void *a) { (void)a; ms(30); __atomic_store_n(&words[2], 1, __ATOMIC_SEQ_CST); syscall(SYS_futex, &words[2], 129, 1, 0, 0, 0); return 0; }
static void t_futex(void) {
    pthread_mutexattr_t a; pthread_t t; int st; uint32_t *w = mmap(0, 4096, 3, MAP_SHARED | MAP_ANONYMOUS, -1, 0); CHECK(w != MAP_FAILED);
    pid_t p = fork(); if (!p) { while (!*w) syscall(SYS_futex, w, 0, 0, 0, 0, 0); _exit(3); } ms(30); *w = 1; syscall(SYS_futex, w, 1, 1, 0, 0, 0);
    CHECK(waitpid(p, &st, 0) == p && WEXITSTATUS(st) == 3);
    rob = (void *)(w + 64); pthread_mutexattr_init(&a); pthread_mutexattr_setrobust(&a, PTHREAD_MUTEX_ROBUST); pthread_mutexattr_setpshared(&a, 1); pthread_mutex_init(rob, &a);
    CHECK(!pthread_create(&t, 0, die, 0) && !pthread_join(t, 0)); CHECK(pthread_mutex_lock(rob) == EOWNERDEAD && !pthread_mutex_consistent(rob) && !pthread_mutex_unlock(rob));
    p = fork(); if (!p) { pthread_mutex_lock(rob); _exit(0); } waitpid(p, 0, 0); CHECK(pthread_mutex_lock(rob) == EOWNERDEAD);
    struct waitv v[3]; memset(v, 0, sizeof v); for (int i = 0; i < 3; i++) { v[i].uaddr = (uintptr_t)&words[i]; v[i].flags = 2 | 128; }
    CHECK(!pthread_create(&t, 0, wakes, 0)); CHECK(syscall(449, v, 3, 0, 0, 0) == 2); pthread_join(t, 0);
    CHECK(syscall(449, v, 3, 0, 0, 0) == -1 && errno == EAGAIN);
    pthread_mutexattr_init(&a); pthread_mutexattr_setprotocol(&a, PTHREAD_PRIO_INHERIT); static pthread_mutex_t pi; if (!pthread_mutex_init(&pi, &a)) { CHECK(!pthread_mutex_lock(&pi)); CHECK(!pthread_mutex_unlock(&pi)); }
}
static void t_seccomp(void) {
    int st; pid_t p = fork();
    if (!p) {
        struct sock_filter f[] = { BPF_STMT(BPF_LD | BPF_W | BPF_ABS, offsetof(struct seccomp_data, nr)),
            BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, SYS_getppid, 0, 1), BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_ERRNO | 99),
            BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, SYS_sync, 0, 1), BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_TRAP | 5),
            BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, SYS_acct, 0, 1), BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_KILL_PROCESS), BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_ALLOW) };
        struct sock_fprog g = { sizeof f / sizeof *f, f };
        struct sock_filter bad[] = { BPF_JUMP(BPF_JMP | BPF_JA, 100, 0, 0), BPF_STMT(BPF_RET | BPF_K, 0) }; struct sock_fprog h = { 2, bad };
        CHECK(!prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0)); CHECK(prctl(PR_SET_SECCOMP, 2, &h) == -1 && errno == EINVAL);
        catch(SIGSYS, 0); CHECK(!syscall(SYS_seccomp, 1, 0, &g)); CHECK(syscall(SYS_getppid) == -1 && errno == 99);
        syscall(SYS_sync); CHECK(hits == 1 && last.si_code == 1 && last.si_errno == 5 && last.si_syscall == SYS_sync);
        CHECK(prctl(PR_GET_SECCOMP) == 2);
        pid_t c = fork(); if (!c) { CHECK(syscall(SYS_getppid) == -1 && errno == 99); _exit(0); } CHECK(waitpid(c, &st, 0) == c && st == 0);
        syscall(SYS_acct, 0); _exit(9);
    }
    CHECK(waitpid(p, &st, 0) == p && WIFSIGNALED(st) && WTERMSIG(st) == SIGSYS);
}
static int lk(int f, int cmd, int type, off_t s, off_t n) { struct flock l = { .l_type = type, .l_start = s, .l_len = n }; return fcntl(f, cmd, &l); }
static void t_locks(void) {
    char n[] = "/tmp/lockXXXXXX"; int f = mkstemp(n), g = open(n, O_RDWR), st; CHECK(f >= 0 && g >= 0); long long a;
    CHECK(!flock(f, LOCK_EX)); CHECK(flock(g, LOCK_EX | LOCK_NB) == -1 && errno == EWOULDBLOCK); CHECK(!flock(f, LOCK_SH) && !flock(g, LOCK_SH | LOCK_NB)); CHECK(!flock(f, LOCK_UN) && !flock(g, LOCK_EX | LOCK_NB));
    pid_t p = fork(); if (!p) { int h = open(n, O_RDWR); CHECK(!flock(h, LOCK_EX)); _exit(4); } ms(40); CHECK(waitpid(p, &st, WNOHANG) == 0); close(f); CHECK(!flock(g, LOCK_UN)); CHECK(waitpid(p, &st, 0) == p && WEXITSTATUS(st) == 4);
    f = open(n, O_RDWR); CHECK(!lk(g, F_SETLK, F_WRLCK, 0, 100)); CHECK(!lk(g, F_SETLK, F_UNLCK, 40, 20));
    p = fork(); if (!p) { CHECK(lk(g, F_SETLK, F_WRLCK, 0, 10) == -1 && (errno == EAGAIN || errno == EACCES)); CHECK(!lk(g, F_SETLK, F_WRLCK, 40, 20)); struct flock l = { .l_type = F_WRLCK, .l_start = 10, .l_len = 80 };
        CHECK(!fcntl(g, F_GETLK, &l) && l.l_type == F_WRLCK && l.l_pid == getppid() && l.l_start == 0 && l.l_len == 40); a = now(); CHECK(!lk(g, F_SETLKW, F_WRLCK, 0, 10)); CHECK(now() - a >= 20); _exit(0); }
    ms(60); CHECK(!close(f)); /* closing any descriptor of the file drops them */ CHECK(waitpid(p, &st, 0) == p && st == 0);
    f = open(n, O_RDWR); CHECK(!lk(f, F_OFD_SETLK, F_WRLCK, 0, 0)); CHECK(lk(g, F_OFD_SETLK, F_RDLCK, 5, 1) == -1); close(f); CHECK(!lk(g, F_OFD_SETLK, F_RDLCK, 5, 1));
    int r = open(n, O_RDONLY); CHECK(lk(r, F_SETLK, F_WRLCK, 0, 1) == -1 && errno == EBADF); CHECK(!lk(g, F_OFD_SETLK, F_UNLCK, 0, 0));
    /* two that wait for each other */
    CHECK(!lk(g, F_SETLK, F_WRLCK, 0, 1)); int up[2]; CHECK(!pipe(up)); p = fork(); if (!p) { CHECK(!lk(g, F_SETLK, F_WRLCK, 1, 1)); (void)!write(up[1], "x", 1); CHECK(!lk(g, F_SETLKW, F_WRLCK, 0, 1)); _exit(0); }
    char c; CHECK(read(up[0], &c, 1) == 1); ms(50); CHECK(lk(g, F_SETLKW, F_WRLCK, 1, 1) == -1 && errno == EDEADLK); CHECK(!lk(g, F_SETLK, F_UNLCK, 0, 0)); CHECK(waitpid(p, &st, 0) == p && st == 0); unlink(n);
}
static void t_pidfd(void) {
    int st, up[2]; CHECK(!pipe(up)); pid_t p = fork(); if (!p) { int x = dup2(up[1], 50); (void)x; for (;;) pause(); } ms(30);
    int f = syscall(434, p, 0); CHECK(f >= 0); struct pollfd q = { f, POLLIN, 0 }; CHECK(poll(&q, 1, 0) == 0);
    int g = syscall(438, f, 50, 0); CHECK(g >= 0); CHECK(write(g, "hi", 2) == 2); char b[4]; CHECK(read(up[0], b, 4) == 2);
    static char mine[16], his[16] = "secret"; struct iovec l = { mine, 7 }, r = { his, 7 }; memset(mine, 0, 16);
    if (IS64) { CHECK(process_vm_readv(p, &l, 1, &r, 1, 0) == 7 && !strcmp(mine, "secret")); strcpy(mine, "public"); CHECK(process_vm_writev(p, &l, 1, &r, 1, 0) == 7); memset(mine, 0, 16); CHECK(process_vm_readv(p, &l, 1, &r, 1, 0) == 7 && !strcmp(mine, "public")); }
    CHECK(!syscall(424, f, SIGTERM, 0, 0)); CHECK(poll(&q, 1, 2000) == 1); siginfo_t i; CHECK(!waitid(3 /* P_PIDFD */, f, &i, WEXITED) && i.si_status == SIGTERM); CHECK(syscall(424, f, 0, 0, 0) == -1 && errno == ESRCH); (void)st;
    CHECK(syscall(434, 999999, 0) == -1 && errno == ESRCH);
}
static void t_files(void) {
    char n[] = "/tmp/copyXXXXXX", m[] = "/tmp/copyXXXXXX", b[64]; int f = mkstemp(n), g = mkstemp(m), up[2], two[2]; CHECK(write(f, "hello, world", 12) == 12);
    if (IS64) { off_t a = 7, z = 3; CHECK(copy_file_range(f, &a, g, &z, 100, 0) == 5 && a == 12 && z == 8); CHECK(pread(g, b, 64, 3) == 5 && !memcmp(b, "world", 5));
        CHECK(!pipe(up) && !pipe(two)); a = 0; CHECK(splice(f, &a, up[1], 0, 100, 0) == 12 && a == 12); CHECK(tee(up[0], two[1], 100, 0) == 12); CHECK(read(two[0], b, 64) == 12 && read(up[0], b, 64) == 12);
        CHECK(write(up[1], "tail", 4) == 4); lseek(g, 0, SEEK_END); CHECK(splice(up[0], 0, g, 0, 100, 0) == 4); CHECK(pread(g, b, 64, 8) == 4 && !memcmp(b, "tail", 4)); CHECK(splice(up[0], 0, g, 0, 100, SPLICE_F_NONBLOCK) == -1 && errno == EAGAIN);
        struct iovec v = { "vm", 2 }; CHECK(vmsplice(up[1], &v, 1, 0) == 2 && read(up[0], b, 64) == 2); }
    unlink(n); unlink(m); int a = dup2(1, 60), c = dup2(1, 61); CHECK(a == 60 && c == 61); CHECK(!syscall(436, 60, 61, 4)); CHECK(fcntl(60, F_GETFD) == FD_CLOEXEC); CHECK(!syscall(436, 60, ~0U, 0)); CHECK(fcntl(61, F_GETFD) == -1);
    struct { uint64_t flags, mode, resolve; } h = { O_RDONLY, 0, 0 }; f = syscall(437, AT_FDCWD, "/etc/passwd", &h, sizeof h); CHECK(f >= 0); h.mode = 0600; CHECK(syscall(437, AT_FDCWD, "/etc/passwd", &h, sizeof h) == -1 && errno == EINVAL);
}
struct mq { long flags, max, size, cur, x[4]; };
static void t_queues(void) {
    int st; struct { long t; char b[32]; } m = { 5, "five" }; int q = msgget(IPC_PRIVATE, IPC_CREAT | 0600); CHECK(q >= 0);
    CHECK(!msgsnd(q, &m, 5, 0)); m.t = 2; strcpy(m.b, "two"); CHECK(!msgsnd(q, &m, 4, 0)); CHECK(msgrcv(q, &m, 32, -4, 0) == 4 && m.t == 2 && !strcmp(m.b, "two")); CHECK(msgrcv(q, &m, 32, 9, IPC_NOWAIT) == -1 && errno == ENOMSG); CHECK(msgrcv(q, &m, 2, 0, 0) == -1 && errno == E2BIG); CHECK(msgrcv(q, &m, 32, 0, 0) == 5 && m.t == 5);
    pid_t p = fork(); if (!p) { CHECK(msgrcv(q, &m, 32, 7, 0) == 3); _exit(0); } ms(30); m.t = 7; CHECK(!msgsnd(q, &m, 3, 0)); CHECK(waitpid(p, &st, 0) == p && st == 0); p = fork(); if (!p) { CHECK(msgrcv(q, &m, 32, 7, 0) == -1 && errno == EIDRM - 0 || errno == EINVAL); _exit(0); } ms(30); CHECK(!msgctl(q, IPC_RMID, 0)); CHECK(waitpid(p, &st, 0) == p && st == 0);
    if (!IS64) return;
    struct mq a = { 0, 3, 64 }; unsigned pr; char b[64]; int f = syscall(SYS_mq_open, "tnutest", O_RDWR | O_CREAT | O_EXCL, 0600, &a); CHECK(f >= 0);
    CHECK(!syscall(SYS_mq_timedsend, f, "low", 3, 1, 0) && !syscall(SYS_mq_timedsend, f, "high", 4, 9, 0)); CHECK(!syscall(SYS_mq_getsetattr, f, 0, &a) && a.cur == 2 && a.max == 3);
    CHECK(syscall(SYS_mq_timedreceive, f, b, 64, &pr, 0) == 4 && pr == 9 && !memcmp(b, "high", 4)); CHECK(syscall(SYS_mq_timedreceive, f, b, 64, &pr, 0) == 3);
    struct timespec t; clock_gettime(CLOCK_REALTIME, &t); t.tv_nsec += 50000000; if (t.tv_nsec >= 1000000000) { t.tv_sec++; t.tv_nsec -= 1000000000; } CHECK(syscall(SYS_mq_timedreceive, f, b, 64, 0, &t) == -1 && errno == ETIMEDOUT);
    struct pollfd k = { f, POLLIN, 0 }; CHECK(poll(&k, 1, 0) == 0); p = fork(); if (!p) { ms(20); syscall(SYS_mq_timedsend, f, "x", 1, 0, 0); _exit(0); } CHECK(poll(&k, 1, 2000) == 1); waitpid(p, 0, 0); CHECK(!syscall(SYS_mq_unlink, "tnutest")); CHECK(syscall(SYS_mq_unlink, "tnutest") == -1 && errno == ENOENT);
}
static void *spin(void *a) { long long e = now() + 400; long n = 0; while (now() < e) n++; *(long *)a = n; return 0; }
static void t_sched(void) {
    CHECK(!setpriority(PRIO_PROCESS, 0, 7)); errno = 0; CHECK(getpriority(PRIO_PROCESS, 0) == 7 && !errno); CHECK(!setpriority(PRIO_PROCESS, 0, 0));
    cpu_set_t c, o; CPU_ZERO(&c); CHECK(!sched_getaffinity(0, sizeof o, &o)); int n = CPU_COUNT(&o); CHECK(n >= 1);
    CPU_SET(n - 1, &c); CHECK(!sched_setaffinity(0, sizeof c, &c)); for (int i = 0; i < 20; i++) { CHECK(sched_getcpu() == n - 1); ms(1); sched_yield(); }
    CHECK(!sched_getaffinity(0, sizeof o, &o) && CPU_COUNT(&o) == 1);
    /* two on one processor: the nicer one gets less */
    int up[2]; long a = 0, b = 0; CHECK(!pipe(up)); pid_t p = fork(); if (!p) { setpriority(PRIO_PROCESS, 0, 15); spin(&b); (void)!write(up[1], &b, sizeof b); _exit(0); } spin(&a); CHECK(read(up[0], &b, sizeof b) == sizeof b); waitpid(p, 0, 0); CHECK(a > b * 2);
    CPU_ZERO(&c); CHECK(sched_setaffinity(0, sizeof c, &c) == -1 && errno == EINVAL);
    struct sched_param s = { 10 }; CHECK(!syscall(SYS_sched_setscheduler, 0, SCHED_FIFO, &s) && syscall(SYS_sched_getscheduler, 0) == SCHED_FIFO); s.sched_priority = 0; CHECK(!syscall(SYS_sched_setscheduler, 0, SCHED_OTHER, &s));
    struct rlimit r; CHECK(!getrlimit(RLIMIT_CORE, &r)); r.rlim_cur = 0; r.rlim_max = 0; CHECK(!setrlimit(RLIMIT_CORE, &r)); CHECK(!getrlimit(RLIMIT_CORE, &r) && r.rlim_max == 0);
    struct timex t; memset(&t, 0, sizeof t); CHECK(adjtimex(&t) >= 0 && t.tick == 10000 && t.time.tv_sec > 1000000000);
}
static char *me; static void *execs(void *a) { (void)a; char pid[16]; snprintf(pid, 16, "%d", getpid()); execl(me, me, "after-exec", pid, (char *)0); _exit(1); }
static void t_exec(void) {
    int st; pid_t p = fork(); if (!p) { pthread_t t; pthread_create(&t, 0, execs, 0); for (;;) pause(); } CHECK(waitpid(p, &st, 0) == p && WIFEXITED(st) && WEXITSTATUS(st) == 21);
    p = fork(); if (!p) { setenv("TNU_MARK", "seen", 1); execl(me, me, "environ", (char *)0); _exit(1); } CHECK(waitpid(p, &st, 0) == p && WEXITSTATUS(st) == 22);
}
#if __x86_64__
static volatile int target_word = 5; static __attribute__((noinline)) int target_fn(int x) { __asm__ volatile("nop"); return x + target_word; }
static void *thr(void *a) { ms(20); return a; }
static void t_ptrace(void) {
    int st; struct user_regs_struct r; signal(SIGCHLD, SIG_DFL);
    /* calls: entry and exit, a changed result, a changed call */
    pid_t p = fork(); if (!p) { ptrace(PTRACE_TRACEME, 0, 0, 0); raise(SIGSTOP); long a = syscall(SYS_getppid); long b = syscall(SYS_getuid); ms(30); _exit(a == 4242 && b == getpid() ? 11 : 1); }
    CHECK(waitpid(p, &st, 0) == p && WIFSTOPPED(st) && WSTOPSIG(st) == SIGSTOP); CHECK(!ptrace(PTRACE_SETOPTIONS, p, 0, PTRACE_O_TRACESYSGOOD | PTRACE_O_EXITKILL));
    int in = 0, calls = 0, slept = 0; for (;;) {
        CHECK(!ptrace(PTRACE_SYSCALL, p, 0, 0)); CHECK(waitpid(p, &st, 0) == p); if (WIFEXITED(st)) break; CHECK(WIFSTOPPED(st) && WSTOPSIG(st) == (SIGTRAP | 0x80)); in = !in; CHECK(!ptrace(PTRACE_GETREGS, p, 0, &r));
        struct { unsigned char op, pad[3]; unsigned arch; uint64_t ip, sp, nr, arg[6]; } inf; memset(&inf, 0, sizeof inf); CHECK(ptrace(0x420e, p, sizeof inf, &inf) > 0 && inf.op == (in ? 1 : 2));
        if (in) { calls++; CHECK((long)r.rax == -ENOSYS && inf.nr == r.orig_rax); if (r.orig_rax == SYS_nanosleep || r.orig_rax == SYS_clock_nanosleep) slept++; if (r.orig_rax == SYS_getuid) { r.orig_rax = SYS_getpid; CHECK(!ptrace(PTRACE_SETREGS, p, 0, &r)); } if (r.orig_rax == SYS_getppid) slept |= 256; }
        else if (slept & 256) { slept &= ~256; r.rax = 4242; CHECK(!ptrace(PTRACE_SETREGS, p, 0, &r)); }
    }
    CHECK(WEXITSTATUS(st) == 11 && calls >= 4 && slept == 1);
    /* memory, a breakpoint, single steps */
    p = fork(); if (!p) { ptrace(PTRACE_TRACEME, 0, 0, 0); raise(SIGSTOP); _exit(target_fn(1)); }
    CHECK(waitpid(p, &st, 0) == p); errno = 0; CHECK((int)ptrace(PTRACE_PEEKDATA, p, &target_word, 0) == 5 && !errno); long w = ptrace(PTRACE_PEEKDATA, p, &target_word, 0); CHECK(!ptrace(PTRACE_POKEDATA, p, &target_word, (w & ~0xffffffffL) | 40));
    long code = ptrace(PTRACE_PEEKTEXT, p, target_fn, 0); CHECK(!ptrace(PTRACE_POKETEXT, p, target_fn, (code & ~0xffL) | 0xcc)); CHECK(!ptrace(PTRACE_CONT, p, 0, 0)); CHECK(waitpid(p, &st, 0) == p && WIFSTOPPED(st) && WSTOPSIG(st) == SIGTRAP);
    CHECK(!ptrace(PTRACE_GETREGS, p, 0, &r) && r.rip == (uintptr_t)target_fn + 1); r.rip--; CHECK(!ptrace(PTRACE_SETREGS, p, 0, &r) && !ptrace(PTRACE_POKETEXT, p, target_fn, code)); CHECK(*(unsigned char *)target_fn == (code & 0xff));
    unsigned long long was = r.rip; for (int i = 0; i < 2; i++) { CHECK(!ptrace(PTRACE_SINGLESTEP, p, 0, 0)); CHECK(waitpid(p, &st, 0) == p && WIFSTOPPED(st) && WSTOPSIG(st) == SIGTRAP); CHECK(!ptrace(PTRACE_GETREGS, p, 0, &r) && r.rip > was && r.rip < was + 16); was = r.rip; }
    struct user_fpregs_struct fp; CHECK(!ptrace(PTRACE_GETFPREGS, p, 0, &fp)); CHECK(!ptrace(PTRACE_CONT, p, 0, 0)); CHECK(waitpid(p, &st, 0) == p && WIFEXITED(st) && WEXITSTATUS(st) == 41);
    /* attach to a running one, a signal that is held back, detach */
    int up[2]; CHECK(!pipe(up)); p = fork(); if (!p) { catch(SIGUSR1, SA_RESTART); char c; CHECK(read(up[0], &c, 1) == 1); _exit(hits); }
    ms(30); CHECK(!ptrace(PTRACE_ATTACH, p, 0, 0)); CHECK(waitpid(p, &st, 0) == p && WSTOPSIG(st) == SIGSTOP); CHECK(!ptrace(PTRACE_CONT, p, 0, 0)); ms(10); kill(p, SIGUSR1); CHECK(waitpid(p, &st, 0) == p && WSTOPSIG(st) == SIGUSR1); CHECK(!ptrace(PTRACE_CONT, p, 0, 0));
    kill(p, SIGUSR1); CHECK(waitpid(p, &st, 0) == p && WSTOPSIG(st) == SIGUSR1); siginfo_t si; CHECK(!ptrace(PTRACE_GETSIGINFO, p, 0, &si) && si.si_pid == getpid()); CHECK(!ptrace(PTRACE_DETACH, p, 0, SIGUSR1)); ms(10); CHECK(write(up[1], "x", 1) == 1); CHECK(waitpid(p, &st, 0) == p && WEXITSTATUS(st) == 1);
    /* seize, interrupt; children and threads are followed */
    p = fork(); if (!p) { char c; CHECK(read(up[0], &c, 1) == 1); pthread_t t; pthread_create(&t, 0, thr, 0); pthread_join(t, 0); pid_t k = fork(); if (!k) _exit(3); waitpid(k, &st, 0); k = vfork(); if (!k) _exit(4); waitpid(k, &st, 0); _exit(WEXITSTATUS(st)); }
    ms(20); CHECK(!ptrace(PTRACE_SEIZE, p, 0, PTRACE_O_TRACEFORK | PTRACE_O_TRACECLONE | PTRACE_O_TRACEVFORK | PTRACE_O_TRACEVFORKDONE)); CHECK(!ptrace(PTRACE_INTERRUPT, p, 0, 0)); CHECK(waitpid(p, &st, 0) == p && st >> 16 == PTRACE_EVENT_STOP); CHECK(!ptrace(PTRACE_CONT, p, 0, 0)); CHECK(write(up[1], "x", 1) == 1);
    int ev = 0, ended = 0, status = -1; for (;;) { pid_t q = waitpid(-1, &st, __WALL); if (q < 0) { CHECK(errno == ECHILD); break; } if (WIFEXITED(st)) { ended++; if (q == p) status = WEXITSTATUS(st); continue; } CHECK(WIFSTOPPED(st)); int e = st >> 16; if (e && e < 8) { ev |= 1 << e; unsigned long m = 0; CHECK(!ptrace(PTRACE_GETEVENTMSG, q, 0, &m) && m > 1); } ptrace(PTRACE_CONT, q, 0, e ? 0 : WSTOPSIG(st)); }
    CHECK(ev == (2 | 4 | 8 | 32) && ended == 4 && status == 4);
    /* a tracer that ends lets go */
    p = fork(); if (!p) { char c; _exit(read(up[0], &c, 1) == 1 ? 8 : 1); } pid_t q = fork(); if (!q) { CHECK(!ptrace(PTRACE_ATTACH, p, 0, 0)); waitpid(p, &st, 0); _exit(0); } CHECK(waitpid(q, &st, 0) == q && st == 0); CHECK(write(up[1], "x", 1) == 1); CHECK(waitpid(p, &st, 0) == p && WEXITSTATUS(st) == 8);
}
#else
static void t_ptrace(void) { }
#endif
/* threads share directory and umask */
static void *moves(void *a) { (void)a; CHECK(!chdir("/usr")); umask(017); return 0; }
static void *apart(void *a) { (void)a; CHECK(!unshare(CLONE_FS) && !chdir("/etc")); return 0; }
static void t_cwd(void) { pthread_t t; char b[256]; CHECK(!chdir("/")); CHECK(!pthread_create(&t, 0, moves, 0) && !pthread_join(t, 0)); CHECK(getcwd(b, 256) && !strcmp(b, "/usr")); CHECK(umask(0) == 017); CHECK(!pthread_create(&t, 0, apart, 0) && !pthread_join(t, 0)); CHECK(getcwd(b, 256) && !strcmp(b, "/usr")); }
static struct { const char *n; void (*f)(void); } T[] = { { "siginfo", t_siginfo }, { "stop", t_stop }, { "tty", t_tty }, { "timers", t_timers }, { "futex", t_futex }, { "seccomp", t_seccomp }, { "locks", t_locks },
    { "pidfd", t_pidfd }, { "files", t_files }, { "queues", t_queues }, { "sched", t_sched }, { "exec", t_exec }, { "ptrace", t_ptrace }, { "cwd", t_cwd } };
int main(int c, char **v) {
    static char self[256]; ssize_t k = readlink("/proc/self/exe", self, 255); if (k > 0) self[k] = 0; me = self;
    if (c > 2 && !strcmp(v[1], "after-exec")) return getpid() == atoi(v[2]) && syscall(SYS_gettid) == getpid() ? 21 : 1;
    if (c > 1 && !strcmp(v[1], "environ")) { static char b[8192]; int f = open("/proc/self/environ", O_RDONLY), n = read(f, b, 8191), ok = 0; for (char *p = b; p < b + n; p += strlen(p) + 1) if (!strcmp(p, "TNU_MARK=seen")) ok = 1; char t[64]; snprintf(t, 64, "/proc/self/task/%d/stat", getpid()); return ok && !access(t, R_OK) ? 22 : 1; }
    int bad = 0;
    for (unsigned i = 0; i < sizeof T / sizeof *T; i++) {
        if (c > 1) { int w = 0; for (int j = 1; j < c; j++) w |= !strcmp(v[j], T[i].n); if (!w) continue; }
        fflush(stdout); pid_t p = fork(); if (!p) { alarm(30); T[i].f(); _exit(0); } int st = 0; waitpid(p, &st, 0);
        printf("%s: %s", T[i].n, st ? "FAILED" : "ok"); if (WIFSIGNALED(st)) printf(" (signal %d)", WTERMSIG(st)); puts(""); bad += st != 0;
    }
    return bad;
}
