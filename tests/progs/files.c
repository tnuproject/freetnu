/* What a file is and does beyond reading and writing: its times, its group, who
 * may change it while it runs, locks, and the errors of the calls. "files: N
 * wrong" at the end. Runs on Linux too (as root, on ext4 or tmpfs). */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/epoll.h>
#include <sys/eventfd.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <sys/mount.h>
#include <sys/stat.h>
#include <sys/statvfs.h>
#include <sys/syscall.h>
#include <sys/time.h>
#include <sys/uio.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static int wrong;
#define IS(what, got, want) do { errno = 0; long g_ = (long)(got); int e_ = errno; long w_ = (long)(want); \
    if (g_ == -1 && w_ < 0) g_ = -e_; if (g_ != w_) { wrong++; printf("WRONG %s: %ld (errno %d), expected %ld\n", what, g_, e_, w_); } else printf("ok    %s\n", what); } while (0)

static int64_t ns(struct timespec t) { return t.tv_sec * 1000000000LL + t.tv_nsec; }
static struct stat st(const char *p) { struct stat s; memset(&s, 0, sizeof s); stat(p, &s); return s; }
static void rest(void) { usleep(20000); }
static int make(const char *p, const char *text, int mode) { int f = open(p, O_WRONLY | O_CREAT | O_TRUNC, mode); if (f < 0) return -1; if (text) write(f, text, strlen(text)); fchmod(f, mode); close(f); return 0; }

static void times(const char *d) {
    char p[200], b[8]; sprintf(p, "%s/times", d);
    struct timespec now; clock_gettime(CLOCK_REALTIME, &now);
    rest();
    make(p, "hello", 0644);
    struct stat a = st(p);
    IS("made after now", ns(a.st_mtim) > ns(now) && ns(a.st_mtim) < ns(now) + 5000000000LL, 1);
    IS("not only seconds", a.st_mtim.tv_nsec != 0, 1);
    rest();
    int f = open(p, O_RDONLY); read(f, b, 8); close(f);
    struct stat r = st(p);
    IS("reading moves atime only", ns(r.st_atim) > ns(a.st_atim) && ns(r.st_mtim) == ns(a.st_mtim) && ns(r.st_ctim) == ns(a.st_ctim), 1);
    rest();
    chmod(p, 0600);
    struct stat c = st(p);
    IS("chmod moves ctime only", ns(c.st_ctim) > ns(r.st_ctim) && ns(c.st_mtim) == ns(a.st_mtim), 1);
    f = open(p, O_RDONLY | O_NOATIME); read(f, b, 8); close(f);
    IS("O_NOATIME", ns(st(p).st_atim), ns(c.st_atim));
    struct timespec two[2] = { { 1000, 123456789 }, { 2000, 987654321 } };
    IS("utimensat", utimensat(AT_FDCWD, p, two, 0), 0);
    c = st(p);
    IS("both are kept", c.st_atim.tv_sec == 1000 && c.st_atim.tv_nsec == 123456789 && c.st_mtim.tv_sec == 2000 && c.st_mtim.tv_nsec == 987654321, 1);
    two[0].tv_nsec = UTIME_OMIT; two[1].tv_nsec = UTIME_NOW;
    utimensat(AT_FDCWD, p, two, 0);
    c = st(p);
    IS("omit one", c.st_atim.tv_sec == 1000 && c.st_mtim.tv_sec > 100000, 1);
    two[0].tv_nsec = 1000000000;
    IS("no such nanosecond", utimensat(AT_FDCWD, p, two, 0), -EINVAL);
    struct statx x;
    IS("statx", statx(AT_FDCWD, p, 0, STATX_ALL | 0x1000, &x), 0);
    IS("time of birth", (x.stx_mask & STATX_BTIME) && x.stx_btime.tv_sec * 1000000000LL + x.stx_btime.tv_nsec > ns(now), 1);
    IS("its mount", (x.stx_mask & 0x1000) && *(uint64_t *)((char *)&x + 0x90) > 0, 1);
}

static void owners(const char *d) {
    char p[200], q[260]; sprintf(p, "%s/group", d); mkdir(p, 0777); chown(p, 0, 777); chmod(p, 02777);
    sprintf(q, "%s/f", p); make(q, "", 0644);
    IS("a file gets the group", st(q).st_gid, 777);
    sprintf(q, "%s/d", p); mkdir(q, 0755);
    IS("a directory the bit too", st(q).st_gid == 777 && (st(q).st_mode & 07777) == 02755, 1);
    sprintf(q, "%s/s", p); make(q, "", 0644); chmod(q, 06755); chown(q, 5, 5);
    IS("a new owner: no set-id bits", st(q).st_mode & 07777, 0755);
    IS("fchownat flags", fchownat(AT_FDCWD, q, 0, 0, 9999), -EINVAL);
    IS("fstatat flags", fstatat(AT_FDCWD, q, &(struct stat){ 0 }, 9999), -EINVAL);
    IS("O_CREAT of a directory", open(p, O_RDONLY | O_CREAT, 0644), -EISDIR);
    pid_t c = fork();
    if (!c) { setgid(1000); setuid(1000); int f = open(q, O_RDONLY | O_NOATIME); _exit(f == -1 && errno == EPERM ? 0 : 1); }
    int w; waitpid(c, &w, 0);
    IS("O_NOATIME of another's", w, 0);
}

static void busy(const char *d) {
    char p[200]; sprintf(p, "%s/prog", d);
    char *b = malloc(1 << 22); int f = open("/proc/self/exe", O_RDONLY); int n = 0, k; while ((k = read(f, b + n, (1 << 22) - n)) > 0) n += k; close(f);
    f = open(p, O_WRONLY | O_CREAT | O_TRUNC, 0755); write(f, b, n);
    pid_t c = fork();
    if (!c) { execl(p, p, "sleep", (char *)0); _exit(errno == ETXTBSY ? 3 : 4); }
    int w; waitpid(c, &w, 0);
    IS("what is written does not run", WEXITSTATUS(w), 3);
    close(f);
    int t[2]; pipe(t);
    c = fork();
    if (!c) { dup2(t[1], 1); close(t[0]); close(t[1]); execl(p, p, "sleep", (char *)0); _exit(4); }
    close(t[1]); read(t[0], b, 1); close(t[0]);
    IS("what runs is not written", open(p, O_WRONLY), -ETXTBSY);
    IS("nor cut", truncate(p, 0), -ETXTBSY);
    kill(c, SIGKILL); waitpid(c, &w, 0);
    IS("afterwards it is", (f = open(p, O_WRONLY)) >= 0, 1);
    close(f); free(b);
}

static void locks(const char *d) {
    char p[200]; sprintf(p, "%s/locks", d); make(p, "0123456789012345678901234567890", 0644);
    int f = open(p, O_RDWR);
    struct flock l = { F_RDLCK, SEEK_SET, 1, 5, 0 }, m = { F_WRLCK, SEEK_SET, 10, 5, 0 };
    fcntl(f, F_SETLK, &m); fcntl(f, F_SETLK, &l);
    pid_t c = fork();
    if (!c) { struct flock x = { F_WRLCK, SEEK_SET, 0, 0, 0 }; fcntl(f, F_GETLK, &x); _exit(x.l_type == F_RDLCK && x.l_start == 1 && x.l_len == 5 && x.l_pid == getppid() ? 0 : 1); }
    int w; waitpid(c, &w, 0);
    IS("the first lock in the way", w, 0);
    close(f);
}

static void ends(const char *d) {
    char p[200], b[64]; sprintf(p, "%s/ends", d); make(p, "0123456789", 0644);
    int t[2]; pipe(t);
    IS("nothing from an empty pipe", read(t[0], b, 0), 0);
    write(t[1], "abc", 3);
    int n = 0; ioctl(t[1], FIONREAD, &n);
    IS("FIONREAD at the other end", n, 3);
    read(t[0], b, 3); close(t[1]);
    struct pollfd h = { t[0], POLLIN, 0 };
    poll(&h, 1, 0);
    IS("hung up, nothing to read", h.revents, POLLHUP);
    close(t[0]);
    int e = eventfd(0, EFD_NONBLOCK); uint64_t v = UINT64_MAX - 1;
    write(e, &v, 8);
    IS("a full eventfd", write(e, &v, 8), -EAGAIN);
    h = (struct pollfd){ e, POLLIN | POLLOUT, 0 }; poll(&h, 1, 0);
    IS("says so", h.revents, POLLIN);
    close(e);
    int f = open(p, O_RDWR);
    struct iovec i = { b, 4 };
    IS("preadv2", syscall(SYS_preadv2, f, &i, 1, 3L, 0L, 0), 4);
    IS("what is there", !memcmp(b, "3456", 4), 1);
    IS("RWF_ unknown", syscall(SYS_preadv2, f, &i, 1, 3L, 0L, 0x4000), -EOPNOTSUPP);
    IS("RWF_APPEND", syscall(SYS_pwritev2, f, &i, 1, 0L, 0L, 0x10), 4);
    IS("at the end", st(p).st_size, 14);
    IS("RWF_SYNC", syscall(SYS_pwritev2, f, &i, 1, 0L, 0L, 4), 4);
    close(f);
    f = open(d, O_RDONLY);
    IS("a directory is not read", pread(f, b, 4, 0), -EISDIR);
    IS("advice about one", syscall(SYS_fadvise64, f, 0L, 0L, 77), -EINVAL);
    close(f);
    IS("advice about nothing", syscall(SYS_fadvise64, -1, 0L, 0L, 0), -EBADF);
    IS("readahead of nothing", readahead(-1, 0, 1), -EBADF);
    symlink("ends", strcat(strcpy(p, d), "/link"));
    IS("readlink into nothing", syscall(SYS_readlink, p, b, 0), -EINVAL);
    IS("readlink of no name", syscall(SYS_readlink, "", b, 9), -ENOENT);
    strcat(strcpy(p, d), "/group/.");
    IS("rmdir .", rmdir(p), -EINVAL);
    strcat(p, ".");
    IS("rmdir ..", rmdir(p), -ENOTEMPTY);
    f = open("/dev/zero", O_RDONLY);
    IS("fsync of /dev/zero", fsync(f), -EINVAL);
    close(f);
    f = memfd_create("m", MFD_ALLOW_SEALING); write(f, "abc", 3); fcntl(f, F_ADD_SEALS, F_SEAL_SHRINK);
    sprintf(p, "/proc/self/fd/%d", f);
    IS("a sealed memfd is not cut", open(p, O_RDWR | O_TRUNC), -EPERM);
    close(f);
    IS("epoll_create(0)", syscall(SYS_epoll_create, 0), -EINVAL);
    IS("mknod of nothing", mknod("/tmp/xx", S_IFMT, 0), -EINVAL);
}

static void mounts(void) {
    mkdir("/tmp/mnt", 0755);
    IS("mount noatime", mount("none", "/tmp/mnt", "tmpfs", MS_NOATIME | MS_NODEV, ""), 0);
    struct statvfs v; statvfs("/tmp/mnt", &v);
    IS("its flags", v.f_flag & (ST_NOATIME | ST_NODEV | ST_RELATIME), ST_NOATIME | ST_NODEV);
    char b[8]; make("/tmp/mnt/a", "abc", 0644); rest();
    struct stat a = st("/tmp/mnt/a");
    int f = open("/tmp/mnt/a", O_RDONLY); read(f, b, 3); close(f);
    IS("no time of reading", ns(st("/tmp/mnt/a").st_atim), ns(a.st_atim));
    symlink("a", "/tmp/mnt/l");
    IS("a link", open("/tmp/mnt/l", O_RDONLY | O_CLOEXEC) >= 0, 1);
    IS("remounted, still noatime", mount("none", "/tmp/mnt", "tmpfs", MS_REMOUNT | MS_NOSUID, "") == 0 && !statvfs("/tmp/mnt", &v) && (v.f_flag & (ST_NOATIME | ST_NOSUID)) == (ST_NOATIME | ST_NOSUID), 1);
    IS("remounted, no links", mount("none", "/tmp/mnt", "tmpfs", MS_REMOUNT | MS_RELATIME | 256, ""), 0);
    IS("no link is followed", open("/tmp/mnt/l", O_RDONLY), -ELOOP);
    char l[8]; IS("but read", readlink("/tmp/mnt/l", l, 8), 1);
    statvfs("/tmp/mnt", &v);
    IS("relatime again", v.f_flag & (ST_NOATIME | ST_RELATIME), ST_RELATIME);
    uint64_t at[4] = { 0x10 | 0x80, 0x70 | 0x200000, 0, 0 };
    IS("mount_setattr", syscall(442, AT_FDCWD, "/tmp/mnt", 0, at, sizeof at), 0);
    statvfs("/tmp/mnt", &v);
    IS("what it set", v.f_flag & (ST_NOATIME | ST_RELATIME | ST_NODIRATIME | 8192), ST_NOATIME | ST_NODIRATIME);
    at[1] = 0;
    IS("atime needs the mask", syscall(442, AT_FDCWD, "/tmp/mnt", 0, at, sizeof at), -EINVAL);
    umount2("/tmp/mnt", MNT_DETACH);
    /* (their own, from before this computer was started: the image may be fresh) */
    struct timespec up; clock_gettime(CLOCK_BOOTTIME, &up);
    IS("files of the system have their dates", st("/bin/sh").st_mtim.tv_sec < time(0) - up.tv_sec, 1);
}

int main(int n, char **v) {
    if (n > 1 && !strcmp(v[1], "sleep")) { write(1, "x", 1); sleep(30); return 0; }
    char d[] = "/var/filesXXXXXX", t[] = "/tmp/filesXXXXXX", c[64];
    for (int i = 0; i < 2; i++) {
        char *p = mkdtemp(i ? t : d);
        printf("-- %s\n", p);
        chmod(p, 0755);
        times(p); owners(p); busy(p); locks(p); ends(p);
        sprintf(c, "rm -rf %s", p); system(c);
    }
    mounts();
    printf("files: %d wrong\n", wrong);
    return wrong != 0;
}
