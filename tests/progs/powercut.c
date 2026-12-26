// powercut DIR: writes files and says on standard output which of them are safe
// ("SAFE number size": fsync has returned; "CFG number": the file that is
// replaced again and again holds at least this), until the power is cut.
// tests/qemu/powercut.py cuts it and looks at the disk:
//   powercut check DIR < what it said    prints what is wrong
#define _GNU_SOURCE
#include <fcntl.h>
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
static const char *dir;
static void fill(uint8_t *b, int n, uint32_t s) { s = s * 2654435761u | 1; for (int i = 0; i < n; i++) { s ^= s << 13; s ^= s >> 17; s ^= s << 5; b[i] = s; } }
static void *big(void *a) {
	static uint8_t b[1 << 20]; char p[200]; snprintf(p, sizeof p, "%s/big", dir);
	for (int k = 0;; k++) { memset(b, k, sizeof b); int f = open(p, O_CREAT | O_TRUNC | O_WRONLY, 0600); for (int i = 0; i < 60; i++) if (write(f, b, sizeof b) < 0) break; close(f); if (k % 3 == 2) unlink(p); }
	return a;
}
static void *cfg(void *a) {
	char p[200], q[200]; snprintf(p, sizeof p, "%s/cfg", dir); snprintf(q, sizeof q, "%s/cfg.new", dir); static uint8_t b[6000];
	for (uint32_t k = 1;; k++) {
		int f = open(q, O_CREAT | O_TRUNC | O_WRONLY, 0600); fill(b, sizeof b, k); memcpy(b, &k, 4); if (write(f, b, sizeof b) < 0) break; fsync(f); close(f);
		rename(q, p); int d = open(dir, O_RDONLY); fsync(d); close(d); char s[40]; write(1, s, snprintf(s, sizeof s, "CFG %u\n", k)); usleep(20000);
	}
	return a;
}
static int check(void) {
	static uint8_t b[400001], w[400001]; uint32_t k, m = 0, safe = 0, seen = 0, cfgs = 0; static int size[1 << 20]; char l[100], p[200]; int n, bad = 0;
	while (fgets(l, sizeof l, stdin)) { if (sscanf(l, "SAFE %u %d", &k, &n) == 2 && k < 1 << 20) { size[k] = n; safe++; if (k > m) m = k; } if (sscanf(l, "CFG %u", &k) == 1) cfgs = k; }
	for (k = 1; k <= m; k++) {
		if (!size[k]) continue;
		snprintf(p, sizeof p, "%s/f%u", dir, k); int f = open(p, O_RDONLY);
		if (f < 0) { if (k % 5 || k + 40 > m + 1) { printf("f%u is missing\n", k); bad++; } continue; }
		n = read(f, b, sizeof b); close(f); seen++; fill(w, size[k], k);
		if (n != size[k] || memcmp(b, w, n)) { int i = 0; while (i < n && b[i] == w[i]) i++; printf("f%u: %d bytes of %d, other from byte %d\n", k, n, size[k], i); bad++; }
	}
	snprintf(p, sizeof p, "%s/cfg", dir); int f = open(p, O_RDONLY); uint32_t at = 0;
	if (f < 0) { if (cfgs) { printf("cfg is missing\n"); bad++; } } else { n = read(f, b, 6000); memcpy(&at, b, 4); fill(w, 6000, at); memcpy(w, &at, 4); if (n != 6000 || memcmp(b, w, 6000) || at < cfgs || at > cfgs + 1) { printf("cfg: %d bytes, number %u, %u was safe\n", n, at, cfgs); bad++; } }
	printf("%u files were safe, %u looked at, cfg %u of %u, %d wrong\n", safe, seen, at, cfgs, bad); return bad != 0;
}
int main(int c, char **v) {
	if (c > 2 && !strcmp(v[1], "check")) { dir = v[2]; return check(); }
	if (c < 2) return 2; dir = v[1]; pthread_t t; pthread_create(&t, 0, big, 0); pthread_create(&t, 0, cfg, 0);
	static uint8_t b[400000];
	for (uint32_t k = 1;; k++) {
		int n = 1 + (k * 7919u * 131u) % 399999; if (k % 3) n = n % 9000 + 1; char p[200], s[60]; snprintf(p, sizeof p, "%s/f%u", dir, k);
		fill(b, n, k); int f = open(p, O_CREAT | O_TRUNC | O_WRONLY, 0600); if (f < 0) { perror(p); return 1; }
		for (int o = 0; o < n;) { int w = n - o > 3000 ? 3000 : n - o; if (write(f, b + o, w) != w) { perror(p); return 1; } o += w; }
		if (fsync(f)) { perror("fsync"); return 1; } close(f); write(1, s, snprintf(s, sizeof s, "SAFE %u %d\n", k, n));
		if (k > 40 && k % 5 == 0) { snprintf(p, sizeof p, "%s/f%u", dir, k - 40); unlink(p); write(1, s, snprintf(s, sizeof s, "GONE %u\n", k - 40)); }
	}
}
