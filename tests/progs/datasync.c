/* fdatasync of contents in place, and of files that change their shape. */
#define _GNU_SOURCE
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>
static int bad; static char b[1 << 20], c[1 << 20];
#define OK(x, n) do { if (!(x)) { bad++; printf("wrong, %s\n", n); } } while (0)
static double now(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec * 1e3 + t.tv_nsec / 1e6; }
int main(int argc, char **argv) {
	const char *n = argc > 1 ? argv[1] : "/var/tmp/datasync"; unlink(n);
	int f = open(n, O_CREAT | O_RDWR, 0644); OK(f >= 0, "open");
	memset(b, 'a', sizeof b); OK(write(f, b, sizeof b) == sizeof b, "write"); OK(!fdatasync(f), "first");
	double t = now(); for (int i = 0; i < 50; i++) { memset(b + 4096 * i, 'b' + i % 20, 4096); OK(pwrite(f, b + 4096 * i, 4096, 4096 * i) == 4096, "pwrite"); OK(!fdatasync(f), "in place"); }
	double a = now(); for (int i = 0; i < 50; i++) { b[i * 4096 + 7] = 'Z'; pwrite(f, b + 4096 * i + 7, 1, 4096 * i + 7); OK(!fsync(f), "fsync"); } double e = now();
	printf("in place %.2f ms, with a commit %.2f ms\n", (a - t) / 50, (e - a) / 50);
	/* longer, shorter, holes, room that is asked for */
	OK(pwrite(f, "end", 3, sizeof b) == 3 && !fdatasync(f), "longer"); struct stat s; fstat(f, &s); OK(s.st_size == sizeof b + 3, "its size");
	OK(!ftruncate(f, sizeof b) && !fdatasync(f), "shorter");
	OK(!fallocate(f, FALLOC_FL_KEEP_SIZE | FALLOC_FL_PUNCH_HOLE, 8192, 8192) && !fdatasync(f), "a hole"); memset(b + 8192, 0, 8192);
	OK(pwrite(f, "in", 2, 8200) == 2 && !fdatasync(f), "into the hole"); memcpy(b + 8200, "in", 2);
	char *m = mmap(0, sizeof b, PROT_READ | PROT_WRITE, MAP_SHARED, f, 0); OK(m != MAP_FAILED, "mmap"); memcpy(m + 40960, "mapped", 6); memcpy(b + 40960, "mapped", 6); OK(!fdatasync(f), "a mapping");
	/* thrown out of memory and read again */
	munmap(m, sizeof b); sync(); posix_fadvise(f, 0, 0, POSIX_FADV_DONTNEED); int d = open("/proc/sys/vm/drop_caches", O_WRONLY); if (d >= 0) { write(d, "3", 1); close(d); }
	OK(pread(f, c, sizeof c, 0) == sizeof c && !memcmp(b, c, sizeof b), "what is there");
	/* a small one, that stays */
	char p[300]; snprintf(p, sizeof p, "%s.s", n); int g = open(p, O_CREAT | O_RDWR | O_TRUNC, 0644); write(g, "0123456789", 10); OK(!fdatasync(g), "small"); pwrite(g, "X", 1, 4); OK(!fdatasync(g), "small, in place");
	char r[20] = ""; pread(g, r, 19, 0); OK(!strcmp(r, "0123X56789"), "the small one"); close(f); close(g); unlink(n); unlink(p);
	puts(bad ? "datasync: wrong" : "datasync: all ok"); return !!bad;
}
