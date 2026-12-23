/* exitrace: a thread ends, and the task its CPU turns to is ended by a signal
 * before it ran. The kernel is then still on the first one's stack and must
 * not free it (0.5.1 did: double fault).
 * One process keeps making threads that end at once; another starts children
 * that sleep, and sends all of them SIGTERM. */
#include <pthread.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static void *nothing(void *a) { return a; }

static void threads(void) {
    for (;;) {
        pthread_t t[8];
        int n = 0;
        for (int i = 0; i < 8; i++) n += pthread_create(&t[n], 0, nothing, 0) == 0;
        for (int i = 0; i < n; i++) pthread_join(t[i], 0);
    }
}

int main(int argc, char **argv) {
    int secs = argc > 1 ? atoi(argv[1]) : 15, bad = 0;
    long ended = 0;
    pid_t busy[4];
    for (int i = 0; i < 4; i++) if (!(busy[i] = fork())) threads();
    for (time_t end = time(0) + secs; time(0) < end;) {
        pid_t p[16];
        for (int i = 0; i < 16; i++) if (!(p[i] = fork())) for (;;) pause();
        usleep(3000);
        for (int i = 0; i < 16; i++) kill(p[i], SIGTERM);
        for (int i = 0; i < 16; i++) {
            int st = 0;
            if (waitpid(p[i], &st, 0) != p[i] || !WIFSIGNALED(st) || WTERMSIG(st) != SIGTERM) bad++; else ended++;
        }
    }
    for (int i = 0; i < 4; i++) { kill(busy[i], SIGKILL); waitpid(busy[i], 0, 0); }
    printf("%s: %ld children ended by the signal while threads ended, %d wrong\n", bad ? "FAIL" : "ok", ended, bad);
    return bad != 0;
}
