/* A new thread has no alternate signal stack, a child by fork has its parent's. */
#define _GNU_SOURCE
#include <pthread.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/wait.h>
#include <unistd.h>
static int bad;
static void ok(const char *what, int good) { printf("%s %s\n", good ? "ok  " : "FAIL", what); bad |= !good; }
static void *thread(void *arg) { stack_t s; *(int *)arg = sigaltstack(0, &s) == 0 && s.ss_flags & SS_DISABLE; return 0; }
int main(void) {
    stack_t s = { .ss_sp = malloc(65536), .ss_size = 65536 }, t;
    ok("sigaltstack", sigaltstack(&s, 0) == 0);
    pthread_t p; int none = 0, st = 0;
    pthread_create(&p, 0, thread, &none); pthread_join(p, 0);
    ok("a thread begins without one", none);
    if (!fork()) _exit(sigaltstack(0, &t) || t.ss_sp != s.ss_sp);
    wait(&st);
    ok("a forked child keeps it", st == 0);
    ok("the first thread has it still", !sigaltstack(0, &t) && t.ss_sp == s.ss_sp);
    return bad;
}
