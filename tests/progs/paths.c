// Paths without the kernel lock (kernel/src/swift/path.rs): each call must say
// the same as the one that goes the long way (a path of more than 384 letters
// does), and nothing may break while others make, move and remove what is
// being looked at.
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <pthread.h>
#include <sched.h>
#include <stdint.h>
#include <stdio.h>
#include <sys/prctl.h>
#include <stdlib.h>
#include <string.h>
#include <sys/file.h>
#include <sys/inotify.h>
#include <sys/mount.h>
#include <sys/resource.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static int wrong;
static void ok(int c, const char *what) { if (!c) { wrong++; printf("WRONG %s (errno %d %s)\n", what, errno, strerror(errno)); fflush(stdout); } }
static double now(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec + t.tv_nsec / 1e9; }

// the same path, too long for the quick way
static const char *far(const char *p) {
    static __thread char b[2048]; char *w = b;
    if (*p == '/') { memset(w, '/', 400); w += 400; } else for (int i = 0; i < 200; i++) { *w++ = '.'; *w++ = '/'; }
    strcpy(w, p); return b;
}
static int st(int d, const char *p, struct stat *s, int fl) { memset(s, 0x55, sizeof *s); int r = syscall(SYS_newfstatat, d, p, s, fl); return r ? -errno : 0; }
static void same(int d, const char *p, const char *who) {
    char w[600]; struct stat a, b; const char *q = far(p);
    for (int fl = 0; fl <= 0x100; fl += 0x100) {
        int x = st(d, p, &a, fl), y = st(d, q, &b, fl);
        if (x != y || (!x && memcmp(&a, &b, sizeof a))) { snprintf(w, 600, "%s: stat %s %x: %d %d; dev %lx %lx ino %lx %lx mode %o %o nlink %ld %ld size %ld %ld blocks %ld %ld bs %ld %ld", who, p, fl, x, y, (long)a.st_dev, (long)b.st_dev, (long)a.st_ino, (long)b.st_ino, a.st_mode, b.st_mode, (long)a.st_nlink, (long)b.st_nlink, (long)a.st_size, (long)b.st_size, (long)a.st_blocks, (long)b.st_blocks, (long)a.st_blksize, (long)b.st_blksize); ok(0, w); }
        uint32_t s[64], t[64]; memset(s, 0, 256); memset(t, 0, 256);
        x = syscall(SYS_statx, d, p, fl, 0xfff, s) ? -errno : 0; y = syscall(SYS_statx, d, q, fl, 0xfff, t) ? -errno : 0;
        snprintf(w, 600, "%s: statx %s %x: %d %d", who, p, fl, x, y); ok(x == y && !memcmp(s, t, 256), w);
    }
    for (int m = 0; m < 8; m++) {
        int x = syscall(SYS_faccessat, d, p, m) ? -errno : 0, y = syscall(SYS_faccessat, d, q, m) ? -errno : 0;
        snprintf(w, 600, "%s: access %s %d: %d %d", who, p, m, x, y); ok(x == y, w);
    }
    char l[600], k[600]; memset(l, 0, 600); memset(k, 0, 600);
    int x = syscall(SYS_readlinkat, d, p, l, 599), y = syscall(SYS_readlinkat, d, q, k, 599); if (x < 0) x = -errno; if (y < 0) y = -errno;
    if (x < 0 || y < 0) { errno = 0; x = syscall(SYS_readlinkat, d, p, l, 599); x = x < 0 ? -errno : x; errno = 0; y = syscall(SYS_readlinkat, d, q, k, 599); y = y < 0 ? -errno : y; }
    snprintf(w, 600, "%s: readlink %s: %d %d %s %s", who, p, x, y, l, k); ok(x == y && !strcmp(l, k), w);
    int flags[] = { O_RDONLY, O_RDONLY | O_CLOEXEC, O_RDONLY | O_DIRECTORY, O_RDONLY | O_NOFOLLOW, O_RDONLY | O_NONBLOCK };
    // (to open a FIFO is to wait)
    for (int i = 0; i < 5 && !strstr(p, "fifo"); i++) {
        int f = syscall(SYS_openat, d, p, flags[i], 0), e = errno, g = syscall(SYS_openat, d, q, flags[i], 0), h = errno;
        snprintf(w, 600, "%s: open %s %x: %d %d %d %d", who, p, flags[i], f, e, g, h); ok((f < 0) == (g < 0) && (f >= 0 || e == h), w);
        if (f >= 0 && g >= 0) {
            char n[64]; memset(l, 0, 600); memset(k, 0, 600);
            snprintf(n, 64, "/proc/self/fd/%d", f); if (readlink(n, l, 599) < 0) l[0] = '?'; snprintf(n, 64, "/proc/self/fd/%d", g); if (readlink(n, k, 599) < 0) k[0] = '?';
            memset(&a, 0, sizeof a); memset(&b, 0, sizeof b); fstat(f, &a); fstat(g, &b);
            snprintf(w, 600, "%s: opened %s %x: %s %s, ino %lx %lx", who, p, flags[i], l, k, (long)a.st_ino, (long)b.st_ino);
            ok(!strcmp(l, k) && a.st_ino == b.st_ino && a.st_dev == b.st_dev && fcntl(f, F_GETFL) == fcntl(g, F_GETFL) && fcntl(f, F_GETFD) == fcntl(g, F_GETFD), w);
        }
        if (f >= 0) ok(!close(f), "close"); if (g >= 0) ok(!close(g), "close");
    }
}
static const char *all[] = { "/", "//", "/.", "/..", "/../..", "/tmp", "/tmp/", "/usr", "/usr/bin", "/usr/bin/", "/usr/bin/..", "/usr/bin/../lib", "/usr/lib/../bin/../lib/", "/bin", "/bin/sh", "/bin/sh/", "/bin/sh/x", "/bin/../etc/passwd",
    "/lib", "/lib/", "/lib/.", "/lib/..", "/lib/nothing", "/etc", "/etc/passwd", "/etc/passwd/", "/etc/passwd/.", "/etc/passwd/..", "/etc/passwd/x", "/etc/shadow", "/etc/nothing", "/nothing/at/all", "/dev", "/dev/", "/dev/null", "/dev/zero", "/dev/tty", "/dev/shm", "/dev/pts",
    "/sys", "/sys/kernel", "/sys/class", "/proc", "/proc/meminfo", "/proc/nothing", "/run", "/root", "/root/.", "/root/x", "/var", "/var/run", "/var/tmp",
    "/tmp/sw", "/tmp/sw/d", "/tmp/sw/d/e/f", "/tmp/sw/d/e/f/", "/tmp/sw/d/./e//f", "/tmp/sw/d/e/../e/f", "/tmp/sw/d/e/../../g", "/tmp/sw/rel", "/tmp/sw/rel/f", "/tmp/sw/rel/../g", "/tmp/sw/abs", "/tmp/sw/abs/f", "/tmp/sw/abs/..", "/tmp/sw/loop", "/tmp/sw/loop/x", "/tmp/sw/dead", "/tmp/sw/dead/x",
    "/tmp/sw/chain", "/tmp/sw/chain/f", "/tmp/sw/up", "/tmp/sw/up/sw/g", "/tmp/sw/root", "/tmp/sw/root/etc/passwd", "/tmp/sw/file", "/tmp/sw/file/", "/tmp/sw/file/x", "/tmp/sw/no", "/tmp/sw/no/x", "/tmp/sw/x", "/tmp/sw/x/f", "/tmp/sw/r", "/tmp/sw/r/f", "/tmp/sw/r/none", "/tmp/sw/group", "/tmp/sw/mine", "/tmp/sw/w", "/tmp/sw/fifo", "/tmp/sw/m", "/tmp/sw/m/in", "/tmp/sw/m/..", "/tmp/sw/m/../g", "/tmp/sw/m/n", "/tmp/sw/b", "/tmp/sw/b/f", "/tmp/sw/etc/passwd", "/tmp/sw/st/l", "/tmp/sw/\xc3\xa8", "/tmp/sw/\xff" };
static const char *rel[] = { ".", "..", "./", "d", "d/e/f", "./d/../g", "../sw/g", "rel/f", "abs/f", "g", "g/", "none", "none/x", "m/in", "up/sw/g", "file", "d/..", "d/e/../..", "d/e/../../.." };
static void put(const char *p, const char *t, int mode) { int f = open(p, O_CREAT | O_WRONLY | O_TRUNC, 0600); ok(f >= 0 && write(f, t, strlen(t)) == (ssize_t)strlen(t), p); close(f); chmod(p, mode); }
static void look(const char *who) {
    for (unsigned i = 0; i < sizeof all / sizeof *all; i++) same(AT_FDCWD, all[i], who);
    ok(!chdir("/tmp/sw") || geteuid(), "chdir");
    int d = open("/tmp/sw", O_RDONLY | O_DIRECTORY), f = open("/tmp/sw/g", O_RDONLY);
    for (unsigned i = 0; i < sizeof rel / sizeof *rel; i++) { same(AT_FDCWD, rel[i], who); same(d, rel[i], who); }
    same(d, "/tmp/sw/g", who); same(f, "x", who); same(99, "x", who); ok(st(AT_FDCWD, "", &(struct stat){}, 0) == -ENOENT, "no name");
    chdir("/usr/lib"); for (unsigned i = 0; i < sizeof rel / sizeof *rel; i++) same(AT_FDCWD, rel[i], who);
    chdir("/proc/self"); same(AT_FDCWD, "..", who); same(AT_FDCWD, "nothing", who);
    chdir("/"); for (unsigned i = 0; i < sizeof rel / sizeof *rel; i++) same(AT_FDCWD, rel[i], who);
    struct stat a, b; ok(!fstat(f, &a) && !stat("/tmp/sw/g", &b) && !memcmp(&a, &b, sizeof a), "fstat and stat"); ok(!st(f, "", &b, AT_EMPTY_PATH) && !memcmp(&a, &b, sizeof a), "fstat by no name");
    close(d); close(f);
}
static void tree(void) {
    system("rm -rf /tmp/sw"); umask(022);
    mkdir("/tmp/sw", 0755); mkdir("/tmp/sw/d", 0755); mkdir("/tmp/sw/d/e", 0755); put("/tmp/sw/d/e/f", "eff", 0644); put("/tmp/sw/g", "gee", 0644);
    symlink("d/e", "/tmp/sw/rel"); symlink("/tmp/sw/d/e", "/tmp/sw/abs"); symlink("loop", "/tmp/sw/loop"); symlink("nowhere", "/tmp/sw/dead"); symlink("rel", "/tmp/sw/chain"); symlink("..", "/tmp/sw/up"); symlink("/", "/tmp/sw/root"); symlink("g", "/tmp/sw/file");
    mkdir("/tmp/sw/no", 0700); put("/tmp/sw/no/x", "x", 0644); mkdir("/tmp/sw/x", 0711); put("/tmp/sw/x/f", "f", 0644); mkdir("/tmp/sw/r", 0744); put("/tmp/sw/r/f", "f", 0644); put("/tmp/sw/group", "g", 0640); chown("/tmp/sw/group", 0, 4242); put("/tmp/sw/mine", "m", 0400); chown("/tmp/sw/mine", 1000, 0); put("/tmp/sw/w", "w", 0222);
    mkfifo("/tmp/sw/fifo", 0644); mkdir("/tmp/sw/m", 0755); mkdir("/tmp/sw/b", 0755); mkdir("/tmp/sw/etc", 0755); mkdir("/tmp/sw/st", 0777); chmod("/tmp/sw/st", 01777); symlink("../g", "/tmp/sw/st/l"); lchown("/tmp/sw/st/l", 1234, 0); put("/tmp/sw/\xc3\xa8", "e", 0644);
    ok(!mount("tmpfs", "/tmp/sw/m", "tmpfs", MS_NOATIME, ""), "mount"); put("/tmp/sw/m/in", "in", 0755); mkdir("/tmp/sw/m/n", 0755); ok(!mount("tmpfs", "/tmp/sw/m/n", "tmpfs", MS_NOEXEC, ""), "mount in it");
    ok(!mount("/tmp/sw/d/e", "/tmp/sw/b", 0, MS_BIND, 0), "bind"); ok(!mount("/etc", "/tmp/sw/etc", 0, MS_BIND, 0), "bind /etc");
}
static void others(void (*f)(void)) { fflush(stdout); pid_t c = fork(); if (!c) { wrong = 0; f(); fflush(stdout); _exit(wrong > 100 ? 100 : wrong); } int s; waitpid(c, &s, 0); if (!WIFEXITED(s) || WEXITSTATUS(s)) { wrong++; printf("WRONG a child: %x\n", s); } }
static void user(void) { gid_t g = 4242; setgroups(1, &g); setgid(1000); setuid(1000); look("1000 with 4242"); }
static void alone(void) { setgroups(0, 0); setgid(1001); setuid(1001); look("1001"); }
static void real(void) { setresuid(1000, 0, 0); for (unsigned i = 0; i < sizeof all / sizeof *all; i++) same(AT_FDCWD, all[i], "really 1000"); }
static void jail(void) { ok(!chroot("/tmp/sw") && !chdir("/"), "chroot"); same(AT_FDCWD, "/g", "jail"); same(AT_FDCWD, "/tmp", "jail"); same(AT_FDCWD, "d/e/f", "jail"); same(AT_FDCWD, "/../../etc/passwd", "jail"); struct stat s; ok(!stat("/g", &s) && s.st_size == 3 && stat("/tmp/sw/g", &s), "what is seen in the jail"); }
static void space(void) { ok(!unshare(CLONE_NEWNS), "unshare"); mount(0, "/", 0, MS_REC | MS_PRIVATE, 0); ok(!mount("tmpfs", "/tmp/sw/d", "tmpfs", 0, ""), "mount in the space"); struct stat s; ok(stat("/tmp/sw/d/e", &s) && errno == ENOENT, "another space sees its own"); put("/tmp/sw/d/here", "h", 0644); same(AT_FDCWD, "/tmp/sw/d/here", "space"); ok(!stat("/tmp/sw/d/here", &s), "its own file"); }

static volatile int stop; static volatile long done[8];
static char *slurp(const char *p, char *b, int n) { int f = open(p, O_RDONLY); if (f < 0) return 0; int g = read(f, b, n - 1); b[g < 0 ? 0 : g] = 0; if (close(f)) ok(0, "close in a hurry"); return b; }
static void *walks(void *x) {
    long k = (long)x; char b[64]; struct stat s;
    while (!stop) {
        // (what is there is what was put there: the name of the file)
        if (slurp("/tmp/sw/c/a/b/file", b, 64)) ok(!strcmp(b, "file") || !*b, "what is in the file");
        if (!stat("/tmp/sw/c/a/b", &s)) ok(S_ISDIR(s.st_mode), "a directory"); else ok(errno == ENOENT, "stat in a hurry");
        if (!lstat("/tmp/sw/c/l", &s)) ok(S_ISLNK(s.st_mode), "a link"); if (!stat("/tmp/sw/c/l/b/file", &s)) ok(S_ISREG(s.st_mode), "a file by a link");
        if (slurp("/tmp/sw/c/l/b/file", b, 64)) ok(!strcmp(b, "file") || !*b, "what is in it, by the link");
        access("/tmp/sw/c/a/b/file", R_OK); readlink("/tmp/sw/c/l", b, 64); stat("/tmp/sw/c/mnt/x", &s); slurp("/tmp/sw/c/mnt/x", b, 64);
        done[k]++;
    }
    return 0;
}
static void *makes(void *x) {
    (void)x; long k = 0;
    while (!stop) {
        mkdir("/tmp/sw/c/a", 0755); mkdir("/tmp/sw/c/a/b", 0755); put("/tmp/sw/c/a/b/file", "file", 0644); symlink("a", "/tmp/sw/c/l");
        if (k++ & 1) rename("/tmp/sw/c/a", "/tmp/sw/c/z"); if (k % 3 == 0) { unlink("/tmp/sw/c/l"); symlink("/tmp/sw/c/z", "/tmp/sw/c/l"); }
        unlink("/tmp/sw/c/a/b/file"); rmdir("/tmp/sw/c/a/b"); rmdir("/tmp/sw/c/a"); unlink("/tmp/sw/c/z/b/file"); rmdir("/tmp/sw/c/z/b"); rmdir("/tmp/sw/c/z"); unlink("/tmp/sw/c/l");
        done[6]++;
    }
    return 0;
}
static void *mounts(void *x) { (void)x; while (!stop) { mkdir("/tmp/sw/c/mnt", 0755); if (!mount("tmpfs", "/tmp/sw/c/mnt", "tmpfs", 0, "")) { put("/tmp/sw/c/mnt/x", "x", 0644); umount2("/tmp/sw/c/mnt", MNT_DETACH); } rmdir("/tmp/sw/c/mnt"); done[7]++; } return 0; }
static void *moves(void *x) { (void)x; char d[64]; long i = 0; while (!stop) { snprintf(d, 64, "/tmp/sw/c/w%ld", i++ & 3); mkdir(d, 0755); if (!chdir(d)) { put("here", "h", 0644); struct stat s; ok(!stat("here", &s) && s.st_size == 1, "where it is"); unlink("here"); } chdir("/"); rmdir(d); done[5]++; } return 0; }
static void *relative(void *x) { long k = (long)x; struct stat s; char b[64]; while (!stop) { stat("here", &s); stat(".", &s); slurp("here", b, 64); open("nothing", O_RDONLY); done[k]++; } return 0; }
static void churn(double secs) {
    mkdir("/tmp/sw/c", 0755); pthread_t t[8]; stop = 0; memset((void *)done, 0, sizeof done);
    void *(*f[])(void *) = { walks, walks, walks, relative, relative, moves, makes, mounts };
    for (long i = 0; i < 8; i++) pthread_create(&t[i], 0, f[i], (void *)i);
    usleep(secs * 1e6); stop = 1; for (int i = 0; i < 8; i++) pthread_join(t[i], 0);
    printf("in a hurry: walks %ld, relative %ld, moves %ld, makes %ld, mounts %ld\n", done[0] + done[1] + done[2], done[3] + done[4], done[5], done[6], done[7]);
    chdir("/"); for (int i = 0; i < 8; i++) ok(done[i] > 0, "one of them did nothing");
    system("rm -rf /tmp/sw/c"); struct stat s; ok(stat("/tmp/sw/c", &s) && errno == ENOENT, "all of it goes");
}
static void rest(void) {
    // many descriptors, and the end of them; locks go with a close; who watches is told
    struct rlimit r = { 64, 64 }, was; getrlimit(RLIMIT_NOFILE, &was); r.rlim_max = was.rlim_max; setrlimit(RLIMIT_NOFILE, &r);
    int f[100], n = 0; while (n < 100 && (f[n] = open("/tmp/sw/g", O_RDONLY)) >= 0) n++; ok(n < 64 && errno == EMFILE && f[n - 1] == 63, "EMFILE"); while (n) close(f[--n]); setrlimit(RLIMIT_NOFILE, &was);
    int a = open("/tmp/sw/g", O_RDWR), b = open("/tmp/sw/g", O_RDONLY); struct flock l = { .l_type = F_WRLCK, .l_whence = SEEK_SET }; ok(!fcntl(a, F_SETLK, &l), "lock"); close(b);
    pid_t c = fork(); if (!c) { struct flock m = { .l_type = F_WRLCK, .l_whence = SEEK_SET }; int g = open("/tmp/sw/g", O_RDWR); _exit(fcntl(g, F_SETLK, &m) != 0); } int s; waitpid(c, &s, 0); ok(WEXITSTATUS(s) == 0, "the lock went with the close of another descriptor");
    b = open("/tmp/sw/g", O_RDONLY); ok(!flock(b, LOCK_EX), "flock"); int d = open("/tmp/sw/g", O_RDONLY); ok(flock(d, LOCK_EX | LOCK_NB) && errno == EWOULDBLOCK, "flock is held"); close(b); ok(!flock(d, LOCK_EX | LOCK_NB), "flock went with the close"); close(d); close(a);
    int i = inotify_init1(IN_NONBLOCK); ok(inotify_add_watch(i, "/tmp/sw", IN_OPEN | IN_CLOSE_NOWRITE | IN_ACCESS) > 0, "watch"); char buf[512], x[8]; b = open("/tmp/sw/g", O_RDONLY); read(b, x, 1); close(b);
    int k = 0; ssize_t g = read(i, buf, 512); for (ssize_t p = 0; p < g; p += sizeof(struct inotify_event) + ((struct inotify_event *)(buf + p))->len) k |= ((struct inotify_event *)(buf + p))->mask; ok((k & 0x31) == 0x31, "who watches the directory is told of all three"); close(i);
    char nm[64], to[200] = ""; const char *q2[] = { "/tmp/sw/chain/f", far("/tmp/sw/chain/f") }; for (int j = 0; j < 2; j++) { b = open(q2[j], O_RDONLY); snprintf(nm, 64, "/proc/self/fd/%d", b); ssize_t z = readlink(nm, to, 199); to[z < 0 ? 0 : z] = 0; ok(!strcmp(to, "/tmp/sw/d/e/f"), "the name of what was opened by a link has none in it"); close(b); }
    // a file without a name lives until it is closed
    put("/tmp/sw/gone", "still", 0644); b = open("/tmp/sw/gone", O_RDONLY); unlink("/tmp/sw/gone"); memset(x, 0, 8); ok(read(b, x, 5) == 5 && !strcmp(x, "still"), "read what has no name"); struct stat q; ok(!fstat(b, &q) && q.st_nlink == 0, "no name left"); ok(!close(b) && close(b) && errno == EBADF, "closed once");
    ok(open((char *)8, O_RDONLY) < 0 && errno == EFAULT, "EFAULT"); ok(syscall(SYS_newfstatat, AT_FDCWD, "/", (void *)8, 0) && errno == EFAULT, "EFAULT for the answer");
}
// ---- all of it once more with mounts of its own: one on a file, one that is
// gone here and not elsewhere, one on another; with another root; with ids of its own
static void speed(const char *who) { struct stat s; double t = now(); for (int i = 0; i < 20000; i++) stat("/tmp/sw/d/e/f", &s); double u = now(); for (int i = 0; i < 20000; i++) close(open("/tmp/sw/d/e/f", O_RDONLY)); double w = now(); printf("%s: stat %.0f ns, open and close %.0f ns\n", who, (u - t) / 2e-5, (w - u) / 2e-5); fflush(stdout); }
static void own(void) {
    ok(!unshare(CLONE_NEWNS), "unshare"); mount(0, "/", 0, MS_REC | MS_PRIVATE, 0); struct stat s, t;
    ok(!umount("/tmp/sw/b"), "gone here"); ok(stat("/tmp/sw/b/f", &s) && errno == ENOENT, "what was below");
    ok(!mount("/tmp/sw/x/f", "/tmp/sw/g", 0, MS_BIND, 0), "a file on a file"); ok(!stat("/tmp/sw/g", &s) && !stat("/tmp/sw/x/f", &t) && s.st_ino == t.st_ino && s.st_size == 1, "the file on it");
    ok(!mount("/usr/lib", "/tmp/sw/r", 0, MS_BIND, 0), "bind"); ok(!mount("/tmp/sw/d", "/tmp/sw/r", 0, MS_BIND, 0), "bind on it"); ok(!stat("/tmp/sw/r/e/f", &s) && s.st_size == 3, "the upper one");
    ok(!mount("t", "/tmp/sw/m/n", "tmpfs", 0, ""), "on another"); put("/tmp/sw/m/n/deep", "deep", 0644);
}
static void owned(void) { own(); look("own mounts"); same(AT_FDCWD, "/tmp/sw/r/e/f", "own"); same(AT_FDCWD, "/tmp/sw/m/n/deep", "own"); same(AT_FDCWD, "/tmp/sw/m/n/../in", "own"); same(AT_FDCWD, "/tmp/sw/b/f", "own"); speed("own mounts"); umount("/tmp/sw/r"); umount("/tmp/sw/g"); look("own mounts, two less"); churn(0.7); }
static void owned_user(void) { own(); user(); }
static void apart(void) {
    ok(!unshare(CLONE_NEWNS), "unshare"); mount(0, "/", 0, MS_REC | MS_PRIVATE, 0); mkdir("/tmp/sw/c", 0755); ok(!mount("/", "/tmp/sw/c", 0, MS_BIND | MS_REC, 0), "the root once more"); mkdir("/tmp/sw/c/tmp/old-root", 0755);
    int back = open("/", O_RDONLY | O_DIRECTORY);
    ok(!syscall(SYS_pivot_root, "/tmp/sw/c", "/tmp/sw/c/tmp/old-root"), "pivot_root"); ok(!chdir("/"), "chdir"); same(back, "etc/passwd", "from outside"); same(back, "tmp/sw/d", "from outside");
    ok(!umount2("/tmp/old-root", MNT_DETACH), "umount"); rmdir("/tmp/old-root"); look("another root"); speed("another root"); close(back); alone();
}
static void mapped(void) {
    int in[2], out[2]; pipe(in); pipe(out); setgroups(0, 0); setgid(1000); setuid(1000); prctl(PR_SET_DUMPABLE, 1); ok(!unshare(CLONE_NEWUSER | CLONE_NEWNS), "ids of its own");
    int f = open("/proc/self/setgroups", O_WRONLY); write(f, "deny", 4); close(f); f = open("/proc/self/uid_map", O_WRONLY); ok(write(f, "0 1000 1", 8) == 8, "uid_map"); close(f); f = open("/proc/self/gid_map", O_WRONLY); ok(write(f, "0 1000 1", 8) == 8, "gid_map"); close(f);
    ok(getuid() == 0, "root of its own"); mount(0, "/", 0, MS_REC | MS_PRIVATE, 0); ok(!mount("t", "/tmp/sw/b", "tmpfs", 0, ""), "a mount of its own"); put("/tmp/sw/b/own", "own", 0600); look("ids of its own"); same(AT_FDCWD, "/tmp/sw/b/own", "ids"); same(AT_FDCWD, "/tmp/sw/mine", "ids"); speed("ids of its own");
}
static void jailed(void) { ok(!chroot("/tmp/sw/etc/.."), "chroot"); ok(!chroot("/") , "chroot again"); same(AT_FDCWD, "/", "jailed"); }

// what Linux says of a link with a slash or a dot behind it
static void ends(void) {
    #define SAYS(w, c) ({ errno = 0; long r_ = (c); if (r_ < 0) r_ = -errno; if (r_ != (w)) { char t_[200]; snprintf(t_, 200, "%s: %ld, not %ld", #c, r_, (long)(w)); ok(0, t_); } })
    struct stat s; char l[64]; int f;
    system("rm -rf /tmp/en; mkdir -p /tmp/en/dir/in; : > /tmp/en/file"); chdir("/tmp/en"); symlink("dir", "link"); symlink("file", "flink"); symlink("none", "dead");
    const char *p[] = { "link", "link/", "link/.", "link//", "link/./", "/tmp/en/link", "/tmp/en/link/", "/tmp/en/link/.", "link/../link/", "link/../link" };
    for (int i = 0; i < 10; i++) {
        int is = i == 0 || i == 5 || i == 9; char w[80];
        snprintf(w, 80, "lstat %s", p[i]); ok(!lstat(p[i], &s) && S_ISLNK(s.st_mode) == is, w);
        SAYS(is ? 3 : -EINVAL, readlink(p[i], l, 64));
        f = open(p[i], O_RDONLY | O_NOFOLLOW); int e = errno; snprintf(w, 80, "open %s: %d %d", p[i], f, e); ok(is ? f < 0 && e == ELOOP : f >= 0, w); if (f >= 0) close(f);
    }
    SAYS(-ENOTDIR, unlink("link/")); SAYS(-EISDIR, unlink("link/.")); SAYS(-ENOTDIR, rmdir("link/")); SAYS(-EINVAL, rmdir("link/.")); SAYS(-ENOTDIR, rename("link/", "new")); SAYS(-EBUSY, rename("link/.", "new"));
    SAYS(-EEXIST, mkdir("link/", 0755)); SAYS(-EEXIST, mkdir("link/.", 0755)); SAYS(-EEXIST, mkdir("dead/", 0755)); SAYS(-ENOTDIR, lstat("flink/", &s)); SAYS(-ENOENT, lstat("dead/", &s)); SAYS(-ENOTDIR, unlink("flink/"));
    SAYS(-ENOTDIR, stat("file/", &s)); SAYS(-ENOTDIR, stat("file/.", &s)); SAYS(-ENOTDIR, open("file/", O_RDONLY)); SAYS(-ENOTDIR, access("flink/", F_OK)); SAYS(-EEXIST, mkdir("file/", 0755)); SAYS(-ENOTDIR, mkdir("file/.", 0755)); SAYS(-ENOTDIR, rename("file/", "new")); SAYS(-EISDIR, open("newfile/", O_RDWR | O_CREAT, 0644));
    SAYS(0, lstat("link", &s)); SAYS(0, lstat("dir/in", &s)); SAYS(0, unlink("link")); SAYS(0, rmdir("dir/in/")); SAYS(0, rename("dir/", "dir2/"));
    chdir("/"); system("rm -rf /tmp/en");
}

int main(int n, char **v) {
    double secs = n > 1 ? atof(v[1]) : 2; tree();
    ends(); look("root"); printf("root\n"); fflush(stdout); others(user); others(alone); others(real); printf("others\n"); fflush(stdout); others(jail); others(space); others(jailed); printf("spaces\n"); fflush(stdout);
    others(owned); others(owned_user); others(apart); others(mapped); printf("own mounts\n"); fflush(stdout);
    rest(); printf("rest\n"); fflush(stdout); churn(secs); look("root again");
    struct stat s; double t = now(); for (int i = 0; i < 20000; i++) stat("/tmp/sw/d/e/f", &s); double u = now(); for (int i = 0; i < 20000; i++) close(open("/tmp/sw/d/e/f", O_RDONLY)); double w = now();
    printf("stat %.0f ns, open and close %.0f ns\n", (u - t) / 2e-5, (w - u) / 2e-5);
    chdir("/"); umount("/tmp/sw/b"); umount("/tmp/sw/etc"); umount("/tmp/sw/m/n"); umount("/tmp/sw/m"); system("rm -rf /tmp/sw");
    printf("paths: %d wrong\n", wrong); return wrong != 0;
}
