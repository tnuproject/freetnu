/* Signals and threads, as database servers use them.
 *  1 pthread_kill to a thread in sigwait
 *  2 kill(pid): every thread blocks the signal, one waits for it in sigwait
 *  3 kill(pid): the first thread blocks the signal, another one has not
 *  4 setrlimit(RLIMIT_NOFILE) and more than 1024 descriptors
 *  6 ppoll with a signal mask, 7 sleep is interrupted in spite of SA_RESTART
 *  8 a blocked signal that is ignored by default arrives in a signalfd
 *  9 munmap of a huge reservation is quick
 *  5 epoll: a closed descriptor is out of the set */
#define _GNU_SOURCE
#include <errno.h>
#include <poll.h>
#include <pthread.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/epoll.h>
#include <sys/eventfd.h>
#include <sys/mman.h>
#include <sys/resource.h>
#include <sys/signalfd.h>
#include <time.h>
#include <unistd.h>

static volatile int got, handled;
static pthread_t handler_thread;
static void on(int s) { (void)s; handled = pthread_equal(pthread_self(), handler_thread) ? 2 : 1; }
static void *waiter(void *a) {
    sigset_t s; int n = 0;
    (void)a; sigemptyset(&s); sigaddset(&s, SIGTERM); sigaddset(&s, SIGHUP);
    if (sigwait(&s, &n) == 0) got = n;
    return 0;
}
static void *open_thread(void *a) {
    sigset_t s; (void)a; sigemptyset(&s); sigaddset(&s, SIGUSR1);
    handler_thread = pthread_self();
    pthread_sigmask(SIG_UNBLOCK, &s, 0);
    for (int i = 0; i < 20 && !handled; i++) usleep(100000);
    return 0;
}
static void check(const char *what, int ok) { printf("%-60s %s\n", what, ok ? "PASS" : "FAIL"); fflush(stdout); }

int main(void) {
    sigset_t s; pthread_t t;
    sigemptyset(&s); sigaddset(&s, SIGTERM); sigaddset(&s, SIGHUP); sigaddset(&s, SIGUSR1);
    pthread_sigmask(SIG_BLOCK, &s, 0);

    pthread_create(&t, 0, waiter, 0); usleep(200000);
    pthread_kill(t, SIGTERM); sleep(1);
    check("pthread_kill reaches sigwait", got == SIGTERM);

    got = 0; pthread_create(&t, 0, waiter, 0); usleep(200000);
    kill(getpid(), SIGHUP); sleep(1);
    check("kill reaches the thread in sigwait", got == SIGHUP);

    signal(SIGUSR1, on);
    pthread_create(&t, 0, open_thread, 0); usleep(200000);
    kill(getpid(), SIGUSR1); pthread_join(t, 0);
    check("kill goes to a thread that has not blocked it", handled == 2);

    struct rlimit r = { 5000, 5000 };
    int ok = setrlimit(RLIMIT_NOFILE, &r) == 0 && getrlimit(RLIMIT_NOFILE, &r) == 0 && r.rlim_cur == 5000;
    int n = 0, last = -1, fd;
    while ((fd = dup(0)) >= 0) { last = fd; n++; }
    check("5000 descriptors, then EMFILE", ok && last == 4999 && errno == EMFILE);
    for (fd = 3; fd <= last; fd++) close(fd);

    int ep = epoll_create1(0), ev = eventfd(1, 0);
    struct epoll_event e = { EPOLLIN, { .u64 = 7 } }, out;
    epoll_ctl(ep, EPOLL_CTL_ADD, ev, &e);
    ok = epoll_wait(ep, &out, 1, 0) == 1; close(ev);
    ok = ok && epoll_wait(ep, &out, 1, 0) == 0;
    int ev2 = eventfd(1, 0); e.data.u64 = 9;
    ok = ok && ev2 == ev && epoll_ctl(ep, EPOLL_CTL_ADD, ev2, &e) == 0 && epoll_wait(ep, &out, 1, 0) == 1 && out.data.u64 == 9;
    check("epoll forgets a closed descriptor", ok);

    /* the signal comes from a child, once before and once during the wait */
    struct sigaction sa = { .sa_handler = on, .sa_flags = SA_RESTART };
    sigaction(SIGUSR1, &sa, 0);
    sigset_t none, now; sigemptyset(&none);
    handled = 0; kill(getpid(), SIGUSR1);
    struct timespec two = { 2, 0 };
    ok = !handled && ppoll(0, 0, &two, &none) == -1 && errno == EINTR && handled;
    handled = 0;
    if (fork() == 0) { usleep(300000); kill(getppid(), SIGUSR1); _exit(0); }
    ok = ok && ppoll(0, 0, &two, &none) == -1 && errno == EINTR && handled;
    sigprocmask(SIG_BLOCK, 0, &now);
    ok = ok && sigismember(&now, SIGUSR1) && ppoll(0, 0, &(struct timespec){ 0, 1000000 }, &none) == 0;
    sigprocmask(SIG_BLOCK, 0, &now);
    check("ppoll applies its signal mask and restores the old one", ok && sigismember(&now, SIGUSR1));

    sigemptyset(&s); sigaddset(&s, SIGUSR1); sigprocmask(SIG_UNBLOCK, &s, 0);
    if (fork() == 0) { usleep(300000); kill(getppid(), SIGUSR1); _exit(0); }
    check("sleep ends with the signal", sleep(5) >= 3);

    sigemptyset(&s); sigaddset(&s, SIGURG); sigprocmask(SIG_BLOCK, &s, 0);
    int sfd = signalfd(-1, &s, SFD_NONBLOCK); struct signalfd_siginfo si;
    kill(getpid(), SIGURG);
    check("blocked SIGURG reaches a signalfd", read(sfd, &si, sizeof si) == sizeof si && si.ssi_signo == SIGURG);

    struct timespec a, b; size_t big = 8ul << 40;
    char *m = mmap(0, big, PROT_NONE, MAP_PRIVATE | MAP_ANONYMOUS | MAP_NORESERVE, -1, 0);
    ok = m != MAP_FAILED && mprotect(m + big / 2, 1 << 20, PROT_READ | PROT_WRITE) == 0;
    if (ok) m[big / 2] = 1;
    clock_gettime(CLOCK_MONOTONIC, &a); ok = ok && munmap(m, big) == 0; clock_gettime(CLOCK_MONOTONIC, &b);
    check("8 TiB are unmapped within a second", ok && b.tv_sec - a.tv_sec < 2);
    puts("sigwait: end");
    _exit(0);
}
