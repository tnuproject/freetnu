// The page cache against itself: threads write and read the pages of one file,
// by read(2), by pread(2) and through mappings, while the cache is emptied and
// the file is synced. Every page says which one it is and how often it was
// written, so that an old, foreign or half page is noticed.
//   pagecache FILE [SECONDS] [MIB]
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <time.h>
#include <unistd.h>
#define PG 4096
static int pages, fd; static const char *path;
static pthread_mutex_t *lock; static uint32_t *ver;
static volatile int stop, bad; static long reads, maps, writes, syncs, drops;

static void make(uint32_t *p, uint32_t i, uint32_t v) { for (int k = 0; k < PG / 4; k++) p[k] = i * 2654435761u ^ v * 40503u ^ k; }
static int check(const uint32_t *p, uint32_t i, uint32_t v, const char *how) {
    for (int k = 0; k < PG / 4; k++) if (p[k] != (i * 2654435761u ^ v * 40503u ^ k)) {
        if (!__sync_fetch_and_add(&bad, 1)) printf("BAD %s: page %u version %u word %d: %08x, not %08x\n", how, i, v, k, p[k], i * 2654435761u ^ v * 40503u ^ k);
        return 0;
    }
    return 1;
}
static uint32_t rnd(uint64_t *s) { *s ^= *s << 13; *s ^= *s >> 7; *s ^= *s << 17; return *s >> 16; }

static void *reader(void *a) {
    uint64_t s = 88172645463325252ull + (long)a * 7919; uint32_t *b = aligned_alloc(PG, PG);
    while (!stop) { uint32_t i = rnd(&s) % pages; pthread_mutex_lock(&lock[i]); ssize_t n = pread(fd, b, PG, (off_t)i * PG); if (n != PG) { bad++; printf("BAD pread: %zd %d\n", n, errno); } else check(b, i, ver[i], "pread"); pthread_mutex_unlock(&lock[i]); __sync_fetch_and_add(&reads, 1); }
    return 0;
}
static void *mapper(void *a) {
    uint64_t s = 1234567 + (long)a * 104729; int f = open(path, O_RDONLY);
    while (!stop) {
        // a stretch of the file, shared or private, page after page or here and there
        uint32_t n = 1 + rnd(&s) % 96, from = rnd(&s) % (pages - n); int priv = rnd(&s) & 1, line = rnd(&s) & 1;
        uint8_t *m = mmap(0, (size_t)n * PG, PROT_READ | (priv ? PROT_WRITE : 0), priv ? MAP_PRIVATE : MAP_SHARED, f, (off_t)from * PG);
        if (m == MAP_FAILED) { bad++; printf("BAD mmap %d\n", errno); break; }
        for (uint32_t k = 0; k < n && !stop; k++) {
            uint32_t j = line ? k : rnd(&s) % n, i = from + j; pthread_mutex_lock(&lock[i]);
            // (private pages that were changed are the mapping's own)
            if (check((uint32_t *)(m + j * (size_t)PG), i, ver[i], priv ? "private" : "shared") && priv && !line) { memset(m + j * (size_t)PG, 1, PG); madvise(m + j * (size_t)PG, PG, MADV_DONTNEED); check((uint32_t *)(m + j * (size_t)PG), i, ver[i], "again"); }
            pthread_mutex_unlock(&lock[i]); __sync_fetch_and_add(&maps, 1);
        }
        munmap(m, (size_t)n * PG);
    }
    close(f); return 0;
}
static void *writer(void *a) {
    uint64_t s = 99 + (long)a * 15485863; uint32_t *b = aligned_alloc(PG, PG);
    while (!stop) { uint32_t i = rnd(&s) % pages; pthread_mutex_lock(&lock[i]); make(b, i, ver[i] + 1); if (pwrite(fd, b, PG, (off_t)i * PG) != PG) { bad++; printf("BAD pwrite %d\n", errno); } else ver[i]++; pthread_mutex_unlock(&lock[i]); __sync_fetch_and_add(&writes, 1); if (rnd(&s) % 64 == 0) usleep(200); }
    return 0;
}
static void *syncer(void *a) {
    while (!stop) { usleep(20000); if (fsync(fd)) { bad++; printf("BAD fsync %d\n", errno); } syncs++; int d = open("/proc/sys/vm/drop_caches", O_WRONLY); if (d >= 0) { if (write(d, "1", 1) == 1) drops++; close(d); } }
    return 0;
}
int main(int c, char **v) {
    path = c > 1 ? v[1] : "pagecache.dat"; int secs = c > 2 ? atoi(v[2]) : 10, mib = c > 3 ? atoi(v[3]) : 64;
    pages = mib * 256; lock = malloc(pages * sizeof *lock); ver = calloc(pages, 4);
    fd = open(path, O_RDWR | O_CREAT | O_TRUNC, 0644); if (fd < 0) { perror(path); return 1; }
    uint32_t *b = aligned_alloc(PG, 64 * PG);
    for (int i = 0; i < pages; i++) { pthread_mutex_init(&lock[i], 0); make(b + (i % 64) * (PG / 4), i, 0); if (i % 64 == 63 && write(fd, b, 64 * PG) != 64 * PG) { perror("write"); return 1; } }
    fsync(fd);
    pthread_t t[16]; int n = 0;
    for (long i = 0; i < 3; i++) pthread_create(&t[n++], 0, reader, (void *)i);
    for (long i = 0; i < 3; i++) pthread_create(&t[n++], 0, mapper, (void *)i);
    for (long i = 0; i < 2; i++) pthread_create(&t[n++], 0, writer, (void *)i);
    pthread_create(&t[n++], 0, syncer, 0);
    for (int i = 0; i < secs * 10 && !bad; i++) usleep(100000);
    stop = 1; while (n) pthread_join(t[--n], 0);
    // and all of it once more, from the disk
    int d = open("/proc/sys/vm/drop_caches", O_WRONLY); fsync(fd); if (d >= 0) { (void)!write(d, "1", 1); close(d); }
    lseek(fd, 0, SEEK_SET);
    for (int i = 0; i < pages; i++) { if (i % 64 == 0 && read(fd, b, 64 * PG) != 64 * PG) { perror("read"); return 1; } check(b + (i % 64) * (PG / 4), i, ver[i], "end"); }
    close(fd); unlink(path);
    printf("pagecache: %ld reads, %ld by mapping, %ld writes, %ld syncs, %ld times emptied: %s\n", reads, maps, writes, syncs, drops, bad ? "WRONG" : "fine");
    return bad != 0;
}
