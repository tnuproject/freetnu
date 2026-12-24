// More memory than there is: every page must come back as it was.
//   swap fill MB PROCS     PROCS programs with MB each, checked twice, with
//                          fork, mremap, mprotect, madvise and mlock in between
//   swap hold MB           fill, say READY, wait for a signal, check
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/wait.h>
#include <unistd.h>
#define PG 4096ul
static uint64_t mix(uint64_t x) { x ^= x >> 33; x *= 0xff51afd7ed558ccdull; x ^= x >> 33; x *= 0xc4ceb9fe1a85ec53ull; return x ^ x >> 33; }
static void fill(uint8_t *m, size_t pages, uint64_t seed) {
	for (size_t p = 0; p < pages; p++) { uint64_t *q = (uint64_t *)(m + p * PG); for (int i = 0; i < 512; i += 7) q[i] = mix(seed + p * 512 + i); }
}
static size_t check(uint8_t *m, size_t pages, uint64_t seed, const char *when) {
	size_t bad = 0;
	for (size_t p = 0; p < pages; p++) {
		uint64_t *q = (uint64_t *)(m + p * PG);
		for (int i = 0; i < 512; i += 7) if (q[i] != mix(seed + p * 512 + i)) { if (!bad++) printf("%s: page %zu word %d: %llx\n", when, p, i, (unsigned long long)q[i]); break; }
	}
	return bad;
}
static volatile int go;
static void sig(int s) { go = 1; }
static int one(size_t mb, uint64_t seed) {
	size_t n = mb << 8, bad = 0;
	uint8_t *m = mmap(0, n * PG, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
	if (m == MAP_FAILED) { perror("mmap"); return 1; }
	uint8_t *l = mmap(0, 64 * PG, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
	if (mlock(l, 64 * PG)) perror("mlock");
	fill(l, 64, seed ^ 5);
	fill(m, n, seed);
	bad += check(m, n, seed, "first");
	// a fork shares what is away too; the child changes its half
	pid_t c = fork();
	if (!c) {
		size_t b = check(m, n / 4, seed, "child");
		fill(m, n / 8, seed + 99);
		b += check(m, n / 8, seed + 99, "child's own");
		_exit(b ? 1 : 0);
	}
	int st = 0;
	waitpid(c, &st, 0);
	if (st) { printf("child: status %x\n", st); bad++; }
	bad += check(m, n, seed, "after the child");
	// away while the protection changes, and while it moves
	if (mprotect(m, n * PG, PROT_READ)) perror("mprotect");
	bad += check(m, n / 2, seed, "read-only");
	if (mprotect(m, n * PG, PROT_READ | PROT_WRITE)) perror("mprotect");
	uint8_t *to = mremap(m, n * PG, (n + 256) * PG, MREMAP_MAYMOVE);
	if (to == MAP_FAILED) { perror("mremap"); return 1; }
	bad += check(to, n, seed, "moved");
	madvise(to, n / 2 * PG, MADV_DONTNEED);
	for (size_t p = 0; p < n / 2; p += 13) if (to[p * PG]) { printf("page %zu not empty after MADV_DONTNEED\n", p); bad++; break; }
	bad += check(to + n / 2 * PG, n - n / 2, seed + (n / 2) * 512, "the rest");
	// a system call that reads from and writes to pages that are away
	int fd = open("/tmp", O_TMPFILE | O_RDWR, 0600);
	if (fd >= 0) {
		uint8_t *half = to + n / 2 * PG;
		size_t k = 512 * PG;
		if (write(fd, half, k) != (ssize_t)k || pread(fd, to, k, 0) != (ssize_t)k) { printf("write/read: %s\n", strerror(errno)); bad++; }
		bad += check(to, 512, seed + (n / 2) * 512, "through a file");
		close(fd);
	}
	bad += check(l, 64, seed ^ 5, "locked");
	munmap(to, (n + 256) * PG);
	return bad != 0;
}
int main(int c, char **v) {
	setvbuf(stdout, 0, _IOLBF, 0);
	if (c < 3) return 2;
	size_t mb = atoi(v[2]);
	if (!strcmp(v[1], "hold")) {
		signal(SIGUSR1, sig);
		uint8_t *m = mmap(0, mb << 20, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
		fill(m, mb << 8, 7);
		printf("READY\n");
		while (!go) usleep(50000);
		size_t b = check(m, mb << 8, 7, "held");
		printf("hold: %s\n", b ? "BAD" : "ok");
		return b != 0;
	}
	int k = c > 3 ? atoi(v[3]) : 1, bad = 0, st;
	for (int i = 0; i < k; i++) if (!fork()) _exit(one(mb, 1000003ull * (i + 1)));
	while (wait(&st) > 0) if (st) { printf("status %x\n", st); bad++; }
	printf("swap: %s\n", bad ? "BAD" : "ok");
	return bad != 0;
}
