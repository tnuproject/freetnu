// What one program's fsync costs, and how long everybody else stands still.
//   fsyncs DIR COUNT [MB]   COUNT times write 4 KiB + fsync in DIR; with MB,
//                           another program writes files of that size meanwhile
#define _GNU_SOURCE
#include <fcntl.h>
#include <pthread.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>
static double now(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec * 1e3 + t.tv_nsec / 1e6; }
static volatile int stop;
static double gap, gaps[4];
// asks for 1 ms again and again: what it gets is what a mouse pointer would
static void *beat(void *a) {
	while (!stop) {
		double t = now(); struct timespec d = { 0, 1000000 };
		nanosleep(&d, 0);
		t = now() - t - 1;
		if (t > gap) gap = t;
		gaps[t > 100 ? 3 : t > 33 ? 2 : t > 8 ? 1 : 0]++;
	}
	return 0;
}
int main(int c, char **v) {
	if (c < 3) return 2;
	char p[300], big[300]; int n = atoi(v[2]), mb = c > 3 ? atoi(v[3]) : 0; pid_t w = 0;
	snprintf(p, sizeof p, "%s/fsyncs.tmp", v[1]); snprintf(big, sizeof big, "%s/fsyncs.big", v[1]);
	if (mb && !(w = fork())) {
		static char b[1 << 20]; memset(b, 7, sizeof b);
		for (;;) { int f = open(big, O_CREAT | O_TRUNC | O_WRONLY, 0600); for (int i = 0; i < mb; i++) if (write(f, b, sizeof b) != sizeof b) break; close(f); }
	}
	int f = open(p, O_CREAT | O_TRUNC | O_RDWR, 0600);
	if (f < 0) { perror(p); return 1; }
	pthread_t t; pthread_create(&t, 0, beat, 0);
	static char b[4096]; double sum = 0, max = 0, all = now();
	for (int i = 0; i < n; i++) {
		memset(b, i, sizeof b);
		pwrite(f, b, sizeof b, (off_t)(i % 256) * 4096);
		double s = now();
		if (fsync(f)) { perror("fsync"); return 1; }
		s = now() - s; sum += s; if (s > max) max = s;
	}
	all = now() - all; stop = 1; pthread_join(t, 0);
	if (w) { kill(w, 9); waitpid(w, 0, 0); unlink(big); }
	unlink(p);
	printf("fsync: %d in %.0f ms, each %.2f ms, longest %.1f ms; others waited up to %.1f ms (over 8: %.0f, over 33: %.0f, over 100: %.0f)\n", n, all, sum / n, max, gap, gaps[1], gaps[2], gaps[3]);
	return 0;
}
