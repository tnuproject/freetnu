/* getrandom(2) and /dev/urandom: right sizes, no repeats, no visible bias,
 * writes accepted, two processes never get the same bytes.   prints "RANDOM-OK" */
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/random.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>
static int bad, n;
#define CHECK(c, ...) do { n++; if (!(c)) { bad++; printf("FAIL "); printf(__VA_ARGS__); printf("\n"); } } while (0)
static unsigned char b[1 << 20];
int main(void) {
    /* odd sizes: exactly that many bytes are written */
    int sizes[] = { 0, 1, 3, 31, 32, 63, 64, 65, 127, 4095, 65537 };
    for (unsigned i = 0; i < sizeof sizes / sizeof *sizes; i++) {
        int s = sizes[i], z = 0;
        memset(b, 0, s + 64);
        CHECK(getrandom(b, s, 0) == s, "getrandom(%d)", s);
        for (int k = s; k < s + 64; k++) z += b[k];
        CHECK(z == 0, "getrandom(%d) wrote past its buffer", s);
    }
    struct timespec t0, t1; clock_gettime(CLOCK_MONOTONIC, &t0);
    CHECK(getrandom(b, sizeof b, 0) == sizeof b, "1 MiB");
    clock_gettime(CLOCK_MONOTONIC, &t1);
    long ones = 0; double chi = 0; int h[256] = { 0 };
    for (unsigned i = 0; i < sizeof b; i++) { ones += __builtin_popcount(b[i]); h[b[i]]++; }
    for (int i = 0; i < 256; i++) { double d = h[i] - 4096.0; chi += d * d / 4096.0; }
    CHECK(labs(ones - (long)sizeof b * 4) < 8000, "bits set %ld", ones);   /* 5.5 sigma */
    CHECK(chi > 140 && chi < 400, "chi-square %.1f (255 degrees of freedom)", chi);
    static unsigned long w[131072]; memcpy(w, b, sizeof b);
    int cmp(const void *x, const void *y);
    qsort(w, 131072, 8, cmp);
    int rep = 0; for (int i = 1; i < 131072; i++) rep += w[i] == w[i - 1];
    CHECK(rep == 0, "%d repeated 64-bit words", rep);
    /* device: read, write, still works */
    int f = open("/dev/urandom", O_RDWR); unsigned char x[32], y[32];
    CHECK(f >= 0 && read(f, x, 32) == 32 && write(f, "seed from a file", 16) == 16 && read(f, y, 32) == 32 && memcmp(x, y, 32), "/dev/urandom");
    /* parent and child after fork */
    int p[2]; if (pipe(p)) return 2;
    if (!fork()) { getrandom(x, 32, 0); write(p[1], x, 32); _exit(0); }
    getrandom(y, 32, 0); read(p[0], x, 32); wait(0);
    CHECK(memcmp(x, y, 32), "same bytes in parent and child");
    printf("1 MiB in %ld ms\n", (t1.tv_sec - t0.tv_sec) * 1000 + (t1.tv_nsec - t0.tv_nsec) / 1000000);
    printf(bad ? "RANDOM-FAILED %d of %d\n" : "RANDOM-OK %d/%d\n", bad ? bad : n, n);
    return bad != 0;
}
int cmp(const void *x, const void *y) { unsigned long a = *(const unsigned long *)x, c = *(const unsigned long *)y; return a < c ? -1 : a > c; }
