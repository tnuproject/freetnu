/* Guest side of tests/qemu/virtio_test.py: block and TCP checks that the
 * shell tools cannot do. Static, built with zig for x86_64-linux-musl.
 *
 *   vtest list                 the kernel's disk list (syscall 507), raw
 *   vtest ro DEV               BLKROGET
 *   vtest wr DEV               write the first sector with what it holds;
 *                              prints the errno
 *   vtest dev PATH             major:minor of a device node
 *   vtest geom DEV             BLKGETSIZE64, BLKSSZGET
 *   vtest stress DEV MIB SEED  random writes and reads in the first MIB MiB,
 *                              checked against a copy in memory; prints the
 *                              FNV-1a hash of what the area must now hold
 *   vtest edges DEV            reads and writes at and past the end
 *   vtest send HOST PORT MIB   connect and send MIB MiB of the pattern
 *   vtest recv PORT            accept one connection, read to its end, print
 *                              the byte count and the FNV-1a hash
 */
#define _GNU_SOURCE
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <netinet/in.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/sysmacros.h>
#include <unistd.h>

#define BLKROGET 0x125E
#define BLKSSZGET 0x1268
#define BLKGETSIZE64 0x80081272

static uint64_t rs;
static uint64_t rnd(void) { rs ^= rs << 13; rs ^= rs >> 7; rs ^= rs << 17; return rs; }
static uint64_t fnv(uint64_t h, const unsigned char *p, size_t n) { while (n--) { h ^= *p++; h *= 0x100000001b3ULL; } return h; }
#define FNV0 0xcbf29ce484222325ULL

/* the byte at position i of the TCP pattern */
static unsigned char pat(uint64_t i) { return (unsigned char)((i * 2654435761u) >> 11); }

static int list(void) {
    static char buf[65536];
    long n = syscall(507, buf, sizeof buf - 1);
    if (n < 0) { perror("syscall 507"); return 1; }
    fwrite(buf, 1, n, stdout);
    return 0;
}

static int stress(const char *dev, long mib, long seed) {
    size_t area = (size_t)mib << 20;
    unsigned char *shadow = malloc(area), *tmp = malloc(1 << 20);
    int fd = open(dev, O_RDWR);
    if (fd < 0 || !shadow || !tmp) { perror(dev); return 1; }
    rs = 0x9E3779B97F4A7C15ULL ^ (uint64_t)seed;
    /* what is there now */
    for (size_t o = 0; o < area; o += 1 << 20)
        if (pread(fd, shadow + o, 1 << 20, o) != 1 << 20) { perror("pread"); return 1; }
    int bad = 0;
    for (int i = 0; i < 400 && !bad; i++) {
        /* any offset, any length up to 1 MiB: sector edges, several requests */
        size_t len = 1 + rnd() % (i % 4 ? 70000 : 1 << 20), off = rnd() % (area - len);
        if (i % 3 != 2) {
            for (size_t k = 0; k < len; k++) tmp[k] = (unsigned char)rnd();
            if (pwrite(fd, tmp, len, off) != (ssize_t)len) { perror("pwrite"); return 1; }
            memcpy(shadow + off, tmp, len);
        } else {
            if (pread(fd, tmp, len, off) != (ssize_t)len) { perror("pread"); return 1; }
            if (memcmp(tmp, shadow + off, len)) { printf("FAIL mismatch at %zu+%zu (round %d)\n", off, len, i); bad = 1; }
        }
    }
    if (fsync(fd)) { perror("fsync"); return 1; }
    for (size_t o = 0; o < area && !bad; o += 1 << 20) {
        if (pread(fd, tmp, 1 << 20, o) != 1 << 20) { perror("pread"); return 1; }
        if (memcmp(tmp, shadow + o, 1 << 20)) { printf("FAIL final mismatch in MiB %zu\n", o >> 20); bad = 1; }
    }
    if (!bad) printf("ok stress %016llx\n", (unsigned long long)fnv(FNV0, shadow, area));
    return bad;
}

static int edges(const char *dev) {
    int fd = open(dev, O_RDWR);
    uint64_t size = 0; int ss = 0, bad = 0;
    if (fd < 0 || ioctl(fd, BLKGETSIZE64, &size) || ioctl(fd, BLKSSZGET, &ss)) { perror(dev); return 1; }
    static unsigned char a[8192], b[8192];
    for (int i = 0; i < 8192; i++) a[i] = (unsigned char)(i * 7 + 3);
    /* the last block, written and read back */
    if (pwrite(fd, a, ss, size - ss) != ss || pread(fd, b, ss, size - ss) != ss || memcmp(a, b, ss)) { printf("FAIL last block\n"); bad = 1; }
    /* a read across the end is cut short, a read at the end gives nothing */
    ssize_t r = pread(fd, b, 2 * ss, size - ss);
    if (r != ss) { printf("FAIL read across the end gave %zd\n", r); bad = 1; }
    r = pread(fd, b, ss, size);
    if (r != 0) { printf("FAIL read at the end gave %zd\n", r); bad = 1; }
    r = pwrite(fd, a, ss, size);
    if (r != -1 || errno != ENOSPC) { printf("FAIL write at the end gave %zd errno %d\n", r, errno); bad = 1; }
    /* one byte in the middle of a block */
    if (pwrite(fd, "X", 1, 12345) != 1 || pread(fd, b, 1, 12345) != 1 || b[0] != 'X') { printf("FAIL one byte\n"); bad = 1; }
    if (!bad) printf("ok edges size=%llu ss=%d\n", (unsigned long long)size, ss);
    return bad;
}

static int tcp_send(const char *host, int port, long mib) {
    int s = socket(AF_INET, SOCK_STREAM, 0);
    struct sockaddr_in a = { .sin_family = AF_INET, .sin_port = htons(port) };
    inet_pton(AF_INET, host, &a.sin_addr);
    if (connect(s, (struct sockaddr *)&a, sizeof a)) { perror("connect"); return 1; }
    static unsigned char buf[65536];
    uint64_t total = (uint64_t)mib << 20, done = 0;
    while (done < total) {
        size_t n = sizeof buf;
        for (size_t i = 0; i < n; i++) buf[i] = pat(done + i);
        for (size_t o = 0; o < n;) { ssize_t w = write(s, buf + o, n - o); if (w <= 0) { perror("write"); return 1; } o += w; }
        done += n;
    }
    shutdown(s, SHUT_WR);
    /* the other side answers with what it counted */
    char ans[64] = {0};
    ssize_t r = read(s, ans, sizeof ans - 1);
    printf("ok send %llu peer=%s\n", (unsigned long long)done, r > 0 ? ans : "?");
    return 0;
}

static int tcp_recv(int port) {
    int l = socket(AF_INET, SOCK_STREAM, 0), one = 1;
    setsockopt(l, SOL_SOCKET, SO_REUSEADDR, &one, sizeof one);
    struct sockaddr_in a = { .sin_family = AF_INET, .sin_port = htons(port) };
    if (bind(l, (struct sockaddr *)&a, sizeof a) || listen(l, 4)) { perror("listen"); return 1; }
    printf("listening\n"); fflush(stdout);
    int s = accept(l, 0, 0);
    if (s < 0) { perror("accept"); return 1; }
    static unsigned char buf[65536];
    uint64_t n = 0, h = FNV0, wrong = 0;
    for (;;) {
        ssize_t r = read(s, buf, sizeof buf);
        if (r < 0) { perror("read"); return 1; }
        if (r == 0) break;
        for (ssize_t i = 0; i < r; i++) if (buf[i] != pat(n + i)) wrong++;
        h = fnv(h, buf, r); n += r;
    }
    char ans[64];
    snprintf(ans, sizeof ans, "%llu", (unsigned long long)n);
    write(s, ans, strlen(ans));
    close(s);
    printf("%s recv %llu %016llx wrong=%llu\n", wrong ? "FAIL" : "ok", (unsigned long long)n, (unsigned long long)h, (unsigned long long)wrong);
    return wrong != 0;
}

int main(int c, char **v) {
    if (c == 2 && !strcmp(v[1], "list")) return list();
    if (c == 3 && (!strcmp(v[1], "ro") || !strcmp(v[1], "geom"))) {
        int fd = open(v[2], O_RDONLY), ro = -1, ss = 0; uint64_t size = 0;
        if (fd < 0 || ioctl(fd, BLKROGET, &ro) || ioctl(fd, BLKGETSIZE64, &size) || ioctl(fd, BLKSSZGET, &ss)) { perror(v[2]); return 1; }
        if (v[1][0] == 'r') printf("ro=%d\n", ro); else printf("size=%llu ss=%d\n", (unsigned long long)size, ss);
        return 0;
    }
    if (c == 3 && !strcmp(v[1], "wr")) {
        static char b[4096];
        int fd = open(v[2], O_RDWR);
        if (fd < 0) { printf("open errno=%d\n", errno); return 0; }
        if (pread(fd, b, sizeof b, 0) != sizeof b) { perror("pread"); return 1; }
        errno = 0;
        ssize_t r = pwrite(fd, b, sizeof b, 0);
        printf("write=%zd errno=%d\n", r, errno);
        return 0;
    }
    if (c == 3 && !strcmp(v[1], "dev")) {
        struct stat st;
        if (stat(v[2], &st)) { perror(v[2]); return 1; }
        printf("%s %u:%u\n", S_ISBLK(st.st_mode) ? "block" : "other", major(st.st_rdev), minor(st.st_rdev));
        return 0;
    }
    if (c == 5 && !strcmp(v[1], "stress")) return stress(v[2], atol(v[3]), atol(v[4]));
    if (c == 3 && !strcmp(v[1], "edges")) return edges(v[2]);
    if (c == 5 && !strcmp(v[1], "send")) return tcp_send(v[2], atoi(v[3]), atol(v[4]));
    if (c == 3 && !strcmp(v[1], "recv")) return tcp_recv(atoi(v[2]));
    fprintf(stderr, "usage: vtest list | ro DEV | wr DEV | dev PATH | geom DEV | stress DEV MIB SEED | edges DEV | send HOST PORT MIB | recv PORT\n");
    return 2;
}
