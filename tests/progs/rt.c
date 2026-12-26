// Real time (SCHED_FIFO, SCHED_RR): goes before ordinary tasks, cannot take everything, is not handed on to
// children with SCHED_RESET_ON_FORK, and may only be asked for within the limit.
// cc -O2 -static rt.c -o rt -lpthread; as root
#define _GNU_SOURCE
#include <errno.h>
#include <poll.h>
#include <pthread.h>
#include <sched.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/resource.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>
#define RESET 0x40000000
static int bad;
static void ok(int c, const char *n) { printf("%s %s\n", c ? "ok  " : "FAIL", n); fflush(stdout); if (!c) bad++; }
static double now(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec + t.tv_nsec * 1e-9; }
static int set(int pid, int pol, int prio) { return syscall(SYS_sched_setscheduler, pid, pol, &prio); }
static int get(int pid) { return syscall(SYS_sched_getscheduler, pid); }
static int prio(int pid) { int p = -1; syscall(SYS_sched_getparam, pid, &p); return p; }
static int child(int (*f)(void)) { int s; pid_t p = fork(); if (!p) _exit(f()); waitpid(p, &s, 0); return WIFEXITED(s) ? WEXITSTATUS(s) : 99; }
static int plain(void) { return !(get(0) == SCHED_OTHER && prio(0) == 0); }
static int same(void) { return !(get(0) == SCHED_RR && prio(0) == 7); }
static int user(void) {
    struct rlimit l = {5, 5}, z = {0, 0}; setrlimit(RLIMIT_RTPRIO, &l); set(0, SCHED_RR | RESET, 9); if (setuid(1000)) return 1;
    if (set(0, SCHED_RR | RESET, 10) == 0 || errno != EPERM) return 2;      // more than both
    if (set(0, SCHED_RR | RESET, 8)) return 3;                              // less than it has
    if (set(0, SCHED_RR, 3) == 0 || errno != EPERM) return 4;               // the mark stays
    if (set(0, SCHED_RR | RESET, 5)) return 5;
    if (set(0, SCHED_RR | RESET, 8) == 0) return 6;                         // more than the limit again
    setrlimit(RLIMIT_RTPRIO, &z); if (set(0, SCHED_OTHER | RESET, 0)) return 7;
    if (set(0, SCHED_RR | RESET, 1) == 0) return 8;                         // and never without one
    return 0;
}
static pid_t spin(int n, int pol, int pr) { pid_t g = 0; for (int i = 0; i < n; i++) { pid_t p = fork(); if (!p) { setpgid(0, g); if (pol) set(0, pol, pr); for (;;) for (volatile int k = 0; k < 100000; k++) ; } setpgid(p, g ? g : p); if (!g) g = p; } return g; }
static void stop(pid_t g, int n) { kill(-g, SIGKILL); while (n--) waitpid(-g, 0, 0); }
static double late(void) { double m = 0; for (int i = 0; i < 200; i++) { double t = now(); poll(0, 0, 3); double d = now() - t - 0.003; if (d > m) m = d; } return m * 1000; }
static int early(void) { set(0, SCHED_RR, 10); double m = late(); fprintf(stderr, "     real time: at most %.1f ms late\n", m); return m > 6; }
int main(void) {
    int n = sysconf(_SC_NPROCESSORS_ONLN);
    ok(set(0, SCHED_RR, 7) == 0 && get(0) == SCHED_RR && prio(0) == 7, "set and read");
    ok(child(same) == 0, "handed on");
    ok(set(0, SCHED_RR | RESET, 7) == 0 && get(0) == (SCHED_RR | RESET) && child(plain) == 0, "not handed on with the mark");
    ok(set(0, SCHED_OTHER, 0) == 0 && set(0, SCHED_RR, 0) == -1 && errno == EINVAL && set(0, SCHED_OTHER, 3) == -1, "wrong values");
    int r = child(user); ok(r == 0, "limits"); if (r) printf("     (%d)\n", r);
    pid_t g = spin(n * 3, 0, 0); ok(child(early) == 0, "before programs that compute"); stop(g, n * 3);
    // as many that never stop as there are processors: the others go on all the same
    g = spin(n, SCHED_FIFO, 50); usleep(300000); double t = now(); volatile long k = 0; while (now() - t < 4) k++; double w = now() - t; struct rusage u; getrusage(RUSAGE_SELF, &u); double c = u.ru_utime.tv_sec + u.ru_utime.tv_usec * 1e-6 + u.ru_stime.tv_sec + u.ru_stime.tv_usec * 1e-6;
    stop(g, n); printf("     beside endless ones: %.2f s of %.1f s\n", c, w); ok(c > 0.05 && w < 6, "nobody starves");
    printf("%s\n", bad ? "FAILED" : "all passed"); return bad != 0;
}
