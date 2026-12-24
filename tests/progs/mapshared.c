/* mapshared DIR... > LIST: map every regular file below the directories
 * MAP_SHARED, as a desktop does with its plugins, and print
 * "FNV-1a-64 size path" for each: tests/qemu/install-server.py complete. */
#define _GNU_SOURCE
#include <fcntl.h>
#include <ftw.h>
#include <stdint.h>
#include <stdio.h>
#include <sys/mman.h>
#include <unistd.h>
static int n, bad;
static int one(const char *p, const struct stat *s, int t, struct FTW *f) {
    (void)f;
    if (t != FTW_F || !S_ISREG(s->st_mode)) return 0;
    uint64_t h = 0xcbf29ce484222325ull;
    if (s->st_size) {
        int fd = open(p, O_RDONLY);
        unsigned char *m = fd < 0 ? MAP_FAILED : mmap(0, s->st_size, PROT_READ, MAP_SHARED, fd, 0);
        if (fd >= 0) close(fd);
        if (m == MAP_FAILED) { fprintf(stderr, "cannot map %s\n", p); bad++; return 0; }
        for (long i = 0; i < s->st_size; i++) h = (h ^ m[i]) * 0x100000001b3ull;
        munmap(m, s->st_size);
    }
    printf("%016llx %lld %s\n", (unsigned long long)h, (long long)s->st_size, p);
    n++;
    return 0;
}
int main(int c, char **v) {
    for (int i = 1; i < c; i++) nftw(v[i], one, 32, FTW_PHYS);
    fprintf(stderr, "MAPPED %d, %d failed\n", n, bad);
    return bad || !n || fflush(stdout);
}
