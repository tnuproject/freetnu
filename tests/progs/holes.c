// Holes in files on a disk, TRIM, guard pages: does what was cut away stay away,
// is room given back, does the disk hear of it.
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <setjmp.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <sys/mount.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>
#include <linux/fiemap.h>
#include <linux/fs.h>
#include <linux/loop.h>
#include <sys/swap.h>

static int bad, all;
static void ok(int c, const char *what, long v) { all++; if (!c) { bad++; printf("NOT %s (%ld, errno %d)\n", what, v, errno); } }
static char buf[4 << 20], got[4 << 20];
static long blocks(int fd) { struct stat s; fstat(fd, &s); return s.st_blocks; }
static int zero(const char *p, long n) { for (long i = 0; i < n; i++) if (p[i]) return 0; return 1; }
static void drop(int fd) { fsync(fd); int d = open("/proc/sys/vm/drop_caches", O_WRONLY); if (d >= 0) { if (write(d, "3", 1) < 0) perror("drop"); close(d); } }
static unsigned long where(int fd) {
  char m[sizeof(struct fiemap) + sizeof(struct fiemap_extent)]; memset(m, 0, sizeof m); struct fiemap *f = (void *)m;
  f->fm_length = 1 << 20; f->fm_extent_count = 1;
  return ioctl(fd, FS_IOC_FIEMAP, f) == 0 && f->fm_mapped_extents ? f->fm_extents[0].fe_physical : 0;
}

static void files(const char *dir) {
  char p[200]; sprintf(p, "%s/cut", dir);
  for (int size = 64 << 10; size <= 4 << 20; size *= 64) {
    // shorter and longer again before anything is written
    int fd = open(p, O_CREAT | O_TRUNC | O_RDWR, 0644);
    memset(buf, 'x', size); ok(write(fd, buf, size) == size, "written", size);
    drop(fd);
    ok(ftruncate(fd, 5000) == 0 && ftruncate(fd, size) == 0, "cut and grown", size);
    drop(fd);
    ok(pread(fd, got, size, 0) == size && got[4999] == 'x' && zero(got + 5000, size - 5000), "what was cut stays away", size);
    ok(blocks(fd) <= 16, "its room is free", blocks(fd));
    // a hole
    ok(pwrite(fd, buf, size, 0) == size, "written again", size); fsync(fd);
    long b = blocks(fd); ok(b >= size / 512 && b <= size / 512 + 16, "all of it there", b);
    ok(fallocate(fd, FALLOC_FL_PUNCH_HOLE | FALLOC_FL_KEEP_SIZE, 8192, 32768) == 0, "punched", size);
    ok(blocks(fd) == b - 64, "less room at once", blocks(fd) - b); fsync(fd);
    ok(labs(blocks(fd) - (b - 64)) <= 8, "less room on the disk", blocks(fd) - b);
    drop(fd);
    ok(pread(fd, got, size, 0) == size && zero(got + 8192, 32768) && !memcmp(got, buf, 8192) && !memcmp(got + 40960, buf, size - 40960), "zeros in the hole, the rest is there", size);
    ok(lseek(fd, 0, SEEK_HOLE) == 8192, "SEEK_HOLE", lseek(fd, 0, SEEK_HOLE)); ok(lseek(fd, 8192, SEEK_DATA) == 40960, "SEEK_DATA", lseek(fd, 8192, SEEK_DATA));
    ok(pwrite(fd, "new", 3, 12288) == 3, "into the hole", 0); drop(fd);
    ok(pread(fd, got, 8192, 8192) == 8192 && zero(got, 4096) && !memcmp(got + 4096, "new", 3) && zero(got + 4099, 4093), "new data in the hole", 0);
    close(fd);
  }
  unlink(p);
}

// room asked for and not used: zeros, one piece, good for swap
static void reserved(const char *dir) {
  char p[200]; sprintf(p, "%s/swap", dir);
  int fd = open(p, O_CREAT | O_TRUNC | O_RDWR, 0600); long size = 16 << 20;
  ok(fallocate(fd, 0, 0, size) == 0, "fallocate", size); long b = blocks(fd);
  ok(b >= size / 512 && b <= size / 512 + 64, "its room is counted", b);
  drop(fd); ok(labs(blocks(fd) - b) <= 64, "and taken", blocks(fd));
  ok(pread(fd, got, 65536, 5 << 20) == 65536 && zero(got, 65536), "zeros", 0);
  for (int i = 0; i < 64; i++) pwrite(fd, buf, 4096, i * 8192L); // (written ones between)
  drop(fd); int good = 1; for (int i = 0; i < 64; i++) good &= pread(fd, got, 8192, i * 8192L) == 8192 && !memcmp(got, buf, 4096) && zero(got + 4096, 4096);
  ok(good, "written and not", 0); ok(labs(blocks(fd) - b) <= 64, "the room is the same", blocks(fd));
  unsigned h[1024] = { 0 }; h[256] = 1; h[257] = size / 4096 - 1; memcpy((char *)h + 4086, "SWAPSPACE2", 10); pwrite(fd, h, 4096, 0);
  ok(swapon(p, 0) == 0, "swapon", 0); if (bad) { FILE *f = popen("dmesg | grep swap | tail -3", "r"); char l[300]; while (fgets(l, 300, f)) printf("%s", l); pclose(f); } ok(swapoff(p) == 0, "swapoff", 0);
  ok(fallocate(fd, FALLOC_FL_PUNCH_HOLE | FALLOC_FL_KEEP_SIZE, 1 << 20, 1 << 20) == 0, "punched", 0); drop(fd);
  ok(labs(blocks(fd) - (b - 2048)) <= 64, "less room", blocks(fd)); ok(swapon(p, 0) == -1 && errno == EINVAL, "no swap with holes", 0);
  ok(fallocate(fd, 0, 1 << 20, 1 << 20) == 0, "room again", 0); drop(fd); ok(labs(blocks(fd) - b) <= 64, "taken again", blocks(fd)); ok(swapon(p, 0) == 0 && swapoff(p) == 0, "swap again", 0);
  close(fd); unlink(p);
}

static void trim(const char *dev, const char *dir) {
  char p[200]; sprintf(p, "%s/gone", dir);
  int fd = open(p, O_CREAT | O_RDWR, 0644); memset(buf, 'T', sizeof buf);
  ok(write(fd, buf, sizeof buf) == sizeof buf && fsync(fd) == 0, "a file to delete", 0);
  unsigned long at = where(fd); ok(at != 0, "where it is", at);
  close(fd); unlink(p); sync();
  int d = open(dir, O_RDONLY | O_DIRECTORY); struct fstrim_range r = { 0, UINT64_MAX, 0 };
  int e = ioctl(d, FITRIM, &r); ok(e == 0 && r.len > 1 << 20, "FITRIM", e ? -errno : (long)r.len);
  int raw = open(dev, O_RDONLY); ok(pread(raw, got, 65536, at) == 65536 && zero(got, 65536), "the disk has forgotten it", got[0]);
  close(raw); close(d);
}

static sigjmp_buf back; static int code; static void on(int s, siginfo_t *i, void *u) { (void)u; code = s * 100 + i->si_code; siglongjmp(back, 1); }
static int touch(volatile char *p) { code = 0; if (!sigsetjmp(back, 1)) *p = 1; return code; }
static void guards(void) {
  struct sigaction a = { .sa_sigaction = on, .sa_flags = SA_SIGINFO }; sigaction(SIGSEGV, &a, 0); sigaction(SIGBUS, &a, 0);
  char *m = mmap(0, 16384, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0); memset(m, 7, 16384);
  ok(madvise(m + 4096, 4096, 102) == 0, "a guard", 0); ok(touch(m + 4096) / 100 == SIGSEGV, "nobody touches it", code); ok(touch(m) == 0 && touch(m + 8192) == 0, "its neighbours", code);
  ok(write(1, m + 4096, 1) == -1 && errno == EFAULT, "nor the kernel", 0);
  int st; if (!fork()) { signal(SIGSEGV, SIG_DFL); m[4096] = 1; _exit(0); } wait(&st); ok(WIFSIGNALED(st) && WTERMSIG(st) == SIGSEGV, "nor a child", st);
  char *n = mremap(m, 16384, 32768, MREMAP_MAYMOVE); ok(touch(n + 4096) / 100 == SIGSEGV, "it moves along", code);
  ok(madvise(n, 32768, 103) == 0 && touch(n + 4096) == 0 && n[4097] == 0, "taken away: an empty page", code);
  ok(madvise(n, 4096, MADV_HWPOISON) == 0 && touch(n) == SIGBUS * 100 + 4, "broken memory", code); munmap(n, 32768);
}

int main(int c, char **v) {
  guards();
  for (int i = 1; i < c; i++) {
    if (!strncmp(v[i], "/dev/loop", 9)) { // (a file below, that gets holes of its own)
      int l = open(v[i], O_RDWR), b = open("/tmp/below", O_CREAT | O_RDWR | O_TRUNC, 0600);
      ok(ftruncate(b, 100 << 20) == 0 && ioctl(l, LOOP_SET_FD, b) == 0, "loop device", 0); close(l); close(b);
    }
    int before = bad, fd = open(v[i], O_RDWR);
    if (fd < 0) { printf("%s: %s\n", v[i], strerror(errno)); bad++; continue; }
    char name[16] = "holes"; ok(ioctl(fd, 0x40104601, name) == 0, "mkfs", 0); close(fd);
    mkdir("/tmp/h", 0755);
    ok(mount(v[i], "/tmp/h", "ext4", 0, 0) == 0, "mount", 0);
    files("/tmp/h"); reserved("/tmp/h"); trim(v[i], "/tmp/h");
    ok(umount("/tmp/h") == 0, "umount", 0);
    ok(mount(v[i], "/tmp/h", "ext4", 0, 0) == 0 && umount("/tmp/h") == 0, "mount again", 0);
    printf("%s: %s\n", v[i], bad == before ? "well" : "NOT well");
  }
  printf("holes: %d of %d\n", all - bad, all);
  return bad != 0;
}
