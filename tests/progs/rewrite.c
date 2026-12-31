// rewrite DIR [ROUNDS]: a log as databases write it. The last block, not full
// yet, is written again with what has come since, and pieces of any length go
// to a file whose size was made before. The writer is killed at any moment;
// then what the file says in memory and what it says when its pages have been
// let go must be the same, and whole up to where the writer had come.
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>
#define SIZE (96 << 20)
#define FROM 12288
static uint8_t of(uint64_t at, uint32_t s) { uint64_t x = (at / 8 + 1) * 0x9e3779b97f4a7c15ull + s; x ^= x >> 29; x *= 0xbf58476d1ce4e5b9ull; return (x >> 8 * (at % 8)) | 1; }
static uint32_t seed; static uint32_t rnd(void) { seed ^= seed << 13; seed ^= seed >> 17; seed ^= seed << 5; return seed; }
struct shared { volatile uint64_t end, safe, writes; };
static char name[200], next[200];
static void writer(struct shared *s, uint32_t k) {
	seed = k * 7919 + 1; uint8_t *b; if (posix_memalign((void **)&b, 4096, 1 << 20)) _exit(1);
	int direct = k & 1, mapped = k & 2, sized = k % 3;
	unlink(next); int f = open(next, O_CREAT | O_EXCL | O_RDWR | (direct ? O_DIRECT : 0), 0600); if (f < 0) _exit(2);
	if (sized == 0 ? ftruncate(f, SIZE) : sized == 1 ? posix_fallocate(f, 0, SIZE) : 0) _exit(3);
	uint8_t *m = mapped ? mmap(0, SIZE, PROT_READ, MAP_SHARED, f, 0) : 0;
	memset(b, 0, 4096); if (pwrite(f, b, 4096, 0) != 4096) _exit(4); fdatasync(f); rename(next, name);
	uint64_t end = FROM;
	for (;;) {
		uint32_t n = rnd() % 8 ? rnd() % 700 + 1 : rnd() % 60000 + 1; uint64_t a = end & ~511ull, e = end + n; if (e > SIZE - 4096) _exit(0);
		uint64_t z = (e + 511) & ~511ull; for (uint64_t i = a; i < z; i++) b[i - a] = i < FROM ? 0 : i < e ? of(i, k) : 0;
		if (pwrite(f, b, z - a, a) != (ssize_t)(z - a)) _exit(5);
		end = e; s->end = end; s->writes++;
		if (m && rnd() % 4 == 0) { if (m[end - 1] != of(end - 1, k)) { printf("round %u: the mapping has something else at %llu\n", k, (unsigned long long)end - 1); fflush(stdout); _exit(6); } }
		if (rnd() % 3 == 0) { fdatasync(f); s->safe = end; memset(b, 0, 512); memcpy(b, &end, 8); pwrite(f, b, 512, rnd() & 1 ? 4096 : 8192); }
		if (rnd() % 16 == 0) usleep(rnd() % 3000);
	}
}
// what else goes on: small files, and what makes everything be written
static void noise(uint32_t k) { seed = k * 104729 + 3; char p[220]; static char b[9000]; for (uint32_t i = 0;; i++) { snprintf(p, sizeof p, "%s.n%u", name, i % 40); int f = open(p, O_CREAT | O_TRUNC | O_WRONLY, 0600); if (write(f, b, rnd() % sizeof b) < 0) _exit(0); if (rnd() % 3 == 0) fsync(f); close(f); if (rnd() % 30 == 0) sync(); if (rnd() % 5 == 0) unlink(p); } }
static uint64_t whole(uint32_t k, uint64_t end) {
	static uint8_t b[1 << 16]; int f = open(name, O_RDONLY); if (f < 0) return 0; uint64_t at = FROM; ssize_t n;
	while (at < end && (n = pread(f, b, sizeof b, at)) > 0) { for (ssize_t i = 0; i < n && at + i < end; i++) if (b[i] != of(at + i, k)) { close(f); return at + i; } at += n; }
	close(f); return at < end ? at : end;
}
int main(int c, char **v) {
	const char *dir = c > 1 ? v[1] : "/tmp"; int rounds = c > 2 ? atoi(v[2]) : 40, bad = 0; uint64_t writes = 0; snprintf(name, sizeof name, "%s/log0", dir); snprintf(next, sizeof next, "%s/log101", dir);
	struct shared *s = mmap(0, 4096, PROT_READ | PROT_WRITE, MAP_SHARED | MAP_ANONYMOUS, -1, 0); setvbuf(stdout, 0, _IOLBF, 0);
	for (int k = 1; k <= rounds; k++) {
		s->end = s->safe = FROM; s->writes = 0; pid_t w = fork(); if (!w) writer(s, k); pid_t o = fork(); if (!o) noise(k);
		usleep(100000 + k * 37 % 11 * 40000); kill(w, SIGKILL); kill(o, SIGKILL); int st; waitpid(w, &st, 0); waitpid(o, 0, 0); if (WIFEXITED(st) && WEXITSTATUS(st)) { printf("round %d: the writer ended with %d\n", k, WEXITSTATUS(st)); bad++; }
		uint64_t end = s->end, a = whole(k, end); writes += s->writes;
		if (k % 3) sync(); else { int f = open(name, O_RDONLY); fsync(f); close(f); }
		uint64_t m = whole(k, end); int d = open("/proc/sys/vm/drop_caches", O_WRONLY); if (d < 0 || write(d, "3", 1) != 1) printf("drop_caches: %s\n", strerror(errno)); close(d);
		uint64_t z = whole(k, end); if (a != end || m != end || z != end) { printf("round %d: %llu bytes written (%llu safe), whole to %llu in memory, %llu after the sync, %llu on the disk\n", k, (unsigned long long)end, (unsigned long long)s->safe, (unsigned long long)a, (unsigned long long)m, (unsigned long long)z); bad++; }
	}
	printf("rewrite: %d rounds, %llu writes, %d WRONG\n", rounds, (unsigned long long)writes, bad); return bad != 0;
}
