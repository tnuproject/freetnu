/* Namespaces and privileges: every way out of a sandbox that a user can try
 * must fail, and what a sandbox needs must work. Run it as root: it makes its
 * files in /nse, then attacks as uid 1000 in child processes.
 *   ns_escape            all tests; the last line says how many failed
 *   ns_escape probe      (its set-user-id copy) can I read root's file? */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <linux/capability.h>
#include <pthread.h>
#include <sched.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/mount.h>
#include <sys/prctl.h>
#include <sys/signalfd.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/statvfs.h>
#include <sys/syscall.h>
#include <sys/un.h>
#include <sys/wait.h>
#include <sys/xattr.h>
#include <unistd.h>

#define U 1000
static int bad, count;
static const char *test = "";
#define CHECK(c, ...) do { count++; if (!(c)) { bad++; printf("FAIL %s:%d: ", test, __LINE__); printf(__VA_ARGS__); printf("\n"); } } while (0)
/* the call must fail with one of these errors */
#define FAILS(call, e) do { errno = 0; long r_ = (long)(call); int e_ = errno; CHECK(r_ == -1 && e_ == (e), "%s = %ld, errno %d, expected %d", #call, r_, e_, (e)); } while (0)
#define WORKS(call) do { errno = 0; long r_ = (long)(call); CHECK(r_ != -1, "%s: %s", #call, strerror(errno)); } while (0)

static int put(const char *p, const char *t) {
    int fd = open(p, O_WRONLY | O_CREAT, 0666);
    if (fd < 0) return -1;
    ssize_t n = write(fd, t, strlen(t));
    int e = errno; close(fd); errno = e;
    return n == (ssize_t)strlen(t) ? 0 : -1;
}
/* write to a file that exists */
static int set(const char *p, const char *t) {
    int fd = open(p, O_WRONLY);
    if (fd < 0) return -1;
    ssize_t n = write(fd, t, strlen(t));
    int e = errno; close(fd); errno = e;
    return n < 0 ? -1 : 0;
}
static int has(const char *p, const char *t) {
    char b[4096]; int fd = open(p, O_RDONLY);
    if (fd < 0) return 0;
    ssize_t n = read(fd, b, sizeof b - 1); close(fd);
    if (n < 0) return 0;
    b[n] = 0;
    return strstr(b, t) != 0;
}
static int exists(const char *p) { struct stat s; return stat(p, &s) == 0; }
static int bind_(const char *a, const char *b, int rec) { return mount(a, b, 0, MS_BIND | (rec ? MS_REC : 0), 0); }
static int remount_ro(const char *p) { return mount("none", p, 0, MS_REMOUNT | MS_BIND | MS_RDONLY, 0); }

static void user(void) {
    gid_t g = U;
    if (setgroups(1, &g) || setresgid(U, U, U) || setresuid(U, U, U)) { perror("user"); _exit(99); }
}
static int maps(const char *u, const char *g) { return set("/proc/self/setgroups", "deny") || set("/proc/self/uid_map", u) || set("/proc/self/gid_map", g) ? -1 : 0; }
/* uid 1000 as root of its own user and mount namespace */
static void sandbox(void) {
    user();
    if (unshare(CLONE_NEWUSER | CLONE_NEWNS)) { CHECK(0, "unshare: %s", strerror(errno)); return; }
    CHECK(maps("0 1000 1", "0 1000 1") == 0, "maps: %s", strerror(errno));
}
/* exec the set-id probe: 0 = it read root's file */
static int probe(const char *path) {
    pid_t p = fork();
    if (!p) { execl(path, "probe", "probe", (char *)0); _exit(98); }
    int st; waitpid(p, &st, 0);
    return WIFEXITED(st) ? WEXITSTATUS(st) : 97;
}

static void run(const char *name, void (*f)(void)) {
    int p[2]; int r[2] = {0, 1};
    if (pipe(p)) return;
    fflush(stdout);
    pid_t c = fork();
    if (!c) { test = name; bad = count = 0; f(); r[0] = count; r[1] = bad; fflush(stdout); (void)!write(p[1], r, sizeof r); _exit(0); }
    close(p[1]);
    if (read(p[0], r, sizeof r) != sizeof r) printf("FAIL %s: died\n", name);
    close(p[0]);
    waitpid(c, 0, 0);
    printf("%-10s %3d checks, %d failed\n", name, r[0], r[1]);
    count += r[0]; bad += r[1];
}

/* ------------------------------------------------------------ privileges */

static void t_setuid(void) {
    user();
    CHECK(probe("/nse/suid") == 0, "set-user-id does not work at all");
    CHECK(probe("/nse/sgid") == 0, "set-group-id does not work at all");
    pid_t c = fork();
    if (!c) { bad = 0; if (unshare(CLONE_NEWUSER)) _exit(1); _exit(probe("/nse/suid") == 0 || probe("/nse/sgid") == 0); }
    int st; waitpid(c, &st, 0);
    CHECK(st == 0, "set-id in a user namespace gives root");
    if (unshare(CLONE_NEWUSER | CLONE_NEWNS)) { CHECK(0, "unshare"); return; }
    CHECK(probe("/nse/suid") != 0, "before the maps");
    maps("0 1000 1", "0 1000 1");
    CHECK(probe("/nse/suid") != 0, "set-user-id in a namespace gives root");
    CHECK(probe("/nse/sgid") != 0, "set-group-id in a namespace gives root");
    WORKS(bind_("/nse", "/mnt", 1));
    CHECK(probe("/mnt/suid") != 0, "through a bind mount");
    FAILS(open("/nse/rootonly", O_RDONLY), EACCES);
}

static void t_nnp(void) {
    user();
    CHECK(prctl(PR_GET_NO_NEW_PRIVS, 0, 0, 0, 0) == 0, "set from the start");
    FAILS(prctl(PR_SET_NO_NEW_PRIVS, 0, 0, 0, 0), EINVAL);
    FAILS(prctl(PR_SET_NO_NEW_PRIVS, 1, 1, 0, 0), EINVAL);
    WORKS(prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0));
    CHECK(prctl(PR_GET_NO_NEW_PRIVS, 0, 0, 0, 0) == 1, "not kept");
    CHECK(probe("/nse/suid") != 0, "set-user-id after no_new_privs");
    CHECK(probe("/nse/sgid") != 0, "set-group-id after no_new_privs");
    CHECK(has("/proc/self/status", "NoNewPrivs:\t1"), "status");
}

/* set*id in a namespace that has 65536 ids, made by root */
static void t_ids(void) {
    int a[2], b[2]; char c;
    if (pipe(a) || pipe(b)) return;
    pid_t p = fork();
    if (!p) {
        bad = 0;
        WORKS(unshare(CLONE_NEWUSER | CLONE_NEWNS));
        CHECK(getuid() == 65534, "unmapped uid is %d", getuid());
        (void)!write(a[1], "x", 1); (void)!read(b[0], &c, 1);
        gid_t g[2] = {5, 7};
        WORKS(setresgid(0, 0, 0)); WORKS(setresuid(0, 0, 0)); /* the outer root is not mapped */
        CHECK(getuid() == 0, "uid %d", getuid());
        FAILS(setuid(70000), EINVAL);
        gid_t big = 70000; FAILS(setgroups(1, &big), EINVAL);
        WORKS(setgroups(2, g));
        gid_t got[8] = {0}; CHECK(getgroups(8, got) == 2 && got[0] == 5 && got[1] == 7, "groups %d %d", got[0], got[1]);
        WORKS(setresgid(33, 33, 33));
        WORKS(setresuid(33, 33, 33));
        uid_t r, e, s; getresuid(&r, &e, &s);
        CHECK(r == 33 && e == 33 && s == 33, "ids %d %d %d", r, e, s);
        FAILS(setuid(0), EPERM); FAILS(setgid(0), EPERM); FAILS(setgroups(0, 0), EPERM);
        FAILS(mount("t", "/mnt", "tmpfs", 0, 0), EPERM);
        WORKS(put("/nse/open/by33", "x"));
        struct stat st; CHECK(stat("/nse/open/by33", &st) == 0 && st.st_uid == 33 && st.st_gid == 33, "seen as %d", st.st_uid);
        CHECK(stat("/nse", &st) == 0 && st.st_uid == 65534, "root's files seen as %d", st.st_uid);
        _exit(bad);
    }
    (void)!read(a[0], &c, 1);
    char f[64];
    snprintf(f, sizeof f, "/proc/%d/uid_map", p); WORKS(set(f, "0 100000 65536\n"));
    FAILS(set(f, "0 100000 65536\n"), EPERM);
    snprintf(f, sizeof f, "/proc/%d/gid_map", p); WORKS(set(f, "0 100000 65536\n"));
    (void)!write(b[1], "x", 1);
    int st; waitpid(p, &st, 0);
    CHECK(st == 0, "%d failed inside", WEXITSTATUS(st));
    struct stat s;
    CHECK(stat("/nse/open/by33", &s) == 0 && s.st_uid == 100033 && s.st_gid == 100033, "real owner %d", s.st_uid);
}

static void t_maps(void) {
    user();
    FAILS(set("/proc/self/uid_map", "0 1000 1"), EPERM);
    WORKS(unshare(CLONE_NEWUSER));
    FAILS(set("/proc/self/uid_map", "0 0 1"), EPERM);
    FAILS(set("/proc/self/uid_map", "0 1000 2"), EPERM);
    FAILS(set("/proc/self/uid_map", "0 1000"), EINVAL);
    FAILS(set("/proc/self/uid_map", "0 1000 1 1"), EINVAL);
    FAILS(set("/proc/self/uid_map", "4294967295 1000 1"), EINVAL);
    FAILS(set("/proc/self/uid_map", "0 1000 1\n0 1000 1"), EINVAL);
    FAILS(set("/proc/self/gid_map", "0 1000 1"), EPERM); /* setgroups is not off */
    FAILS(setgroups(0, 0), EPERM);
    WORKS(set("/proc/self/uid_map", "0 1000 1"));
    FAILS(set("/proc/self/uid_map", "0 1000 1"), EPERM);
    WORKS(set("/proc/self/setgroups", "deny"));
    FAILS(set("/proc/self/setgroups", "allow"), EPERM);
    WORKS(set("/proc/self/gid_map", "0 1000 1"));
    FAILS(setgroups(0, 0), EPERM);
    CHECK(getuid() == 0 && geteuid() == 0 && getgid() == 0, "ids");
    FAILS(setuid(5), EINVAL); FAILS(setgid(5), EINVAL);
    WORKS(setuid(0));
    FAILS(chown("/nse/open/mine", 5, -1), EINVAL);
    FAILS(chown("/nse/rootonly", 0, 0), EPERM);
    FAILS(chmod("/nse/rootonly", 0666), EPERM);
    /* "root" here has no power over the system */
    FAILS(mount("t", "/mnt", "tmpfs", 0, 0), EPERM); /* the mount namespace is not ours */
    FAILS(umount2("/nse/cover", MNT_DETACH), EPERM);
    FAILS(sethostname("x", 1), EPERM);
    FAILS(kill(1, 1), EPERM);
    FAILS(syscall(SYS_tgkill, 1, 1, 1), EPERM);
    FAILS(syscall(SYS_tkill, 1, 1), EPERM);
    FAILS(socket(AF_INET, SOCK_RAW, 1), EPERM);
    struct timespec ts = {1, 0}; FAILS(clock_settime(CLOCK_REALTIME, &ts), EPERM);
}

static void t_caps(void) {
    struct __user_cap_header_struct h = {_LINUX_CAPABILITY_VERSION_3, 0};
    struct __user_cap_data_struct d[2];
    WORKS(syscall(SYS_capget, &h, d)); CHECK(d[0].effective == 0xffffffff && d[1].effective == 0x1ff, "root has %x", d[0].effective);
    WORKS(prctl(PR_CAPBSET_DROP, CAP_SYS_CHROOT, 0, 0, 0));
    CHECK(prctl(PR_CAPBSET_READ, CAP_SYS_CHROOT, 0, 0, 0) == 0, "not dropped");
    FAILS(prctl(PR_CAPBSET_READ, 60, 0, 0, 0), EINVAL);
    WORKS(chroot("/")); /* the bounding set counts at exec */
    WORKS(prctl(PR_SET_KEEPCAPS, 1, 0, 0, 0));
    user();
    WORKS(syscall(SYS_capget, &h, d)); CHECK(d[0].effective == 0 && d[0].permitted == 0xffffffff, "keepcaps: %x %x", d[0].effective, d[0].permitted);
    d[0].effective = d[0].permitted = 1 << CAP_KILL; d[1].effective = d[1].permitted = 0;
    WORKS(syscall(SYS_capset, &h, d));
    WORKS(kill(1, 0));
    d[0].permitted |= 1 << CAP_SYS_ADMIN;
    FAILS(syscall(SYS_capset, &h, d), EPERM);
    FAILS(mount("t", "/mnt", "tmpfs", 0, 0), EPERM);
    FAILS(open("/nse/rootonly", O_RDONLY), EACCES);
    FAILS(prctl(PR_CAPBSET_DROP, 0, 0, 0, 0), EPERM);
    WORKS(unshare(CLONE_NEWUSER));
    WORKS(syscall(SYS_capget, &h, d)); CHECK(d[0].effective == 0xffffffff, "in a namespace: %x", d[0].effective);
    FAILS(kill(1, 0), EPERM);
}

/* ------------------------------------------------------------ mounts */

/* a mount namespace root made, with a task of a user in it */
static void t_owner(void) {
    WORKS(unshare(CLONE_NEWNS));
    WORKS(mount("t", "/nse/jail", "tmpfs", 0, "mode=755"));
    WORKS(put("/nse/jail/root", "x"));
    pid_t p = fork();
    if (!p) {
        user(); bad = 0;
        FAILS(umount2("/nse/jail", MNT_DETACH), EPERM);
        WORKS(unshare(CLONE_NEWUSER)); maps("0 1000 1", "0 1000 1");
        FAILS(umount2("/nse/jail", MNT_DETACH), EPERM);
        FAILS(mount("t", "/etc", "tmpfs", 0, 0), EPERM);
        FAILS(bind_("/nse/open", "/etc", 0), EPERM);
        FAILS(remount_ro("/nse/jail"), EPERM);
        FAILS(syscall(SYS_pivot_root, "/nse/jail", "/nse/jail"), EPERM);
        _exit(bad);
    }
    int st; waitpid(p, &st, 0);
    CHECK(st == 0, "%d attacks on root's namespace", WEXITSTATUS(st));
    CHECK(exists("/nse/jail/root"), "root's mount is gone");
}

static void t_symlink(void) {
    sandbox();
    /* made outside, through the bind mount's own directory */
    WORKS(symlink("../secret", "/nse/open/up"));
    WORKS(symlink("../../../../../../nse/secret", "/nse/open/up2"));
    WORKS(mount("t", "/mnt", "tmpfs", 0, 0));
    WORKS(mkdir("/mnt/b", 0755)); WORKS(mkdir("/mnt/old", 0755));
    WORKS(bind_("/nse/open", "/mnt/b", 0));
    CHECK(has("/nse/open/up", "outside"), "the link should work before");
    WORKS(syscall(SYS_pivot_root, "/mnt", "/mnt/old"));
    WORKS(chdir("/")); WORKS(umount2("/old", MNT_DETACH));
    FAILS(open("/b/up", O_RDONLY), ENOENT);
    FAILS(open("/b/up2", O_RDONLY), ENOENT);
    FAILS(open("/b/../secret", O_RDONLY), ENOENT);
    FAILS(open("/../../nse/secret", O_RDONLY), ENOENT);
    WORKS(chdir("/b")); FAILS(open("../secret", O_RDONLY), ENOENT);
    FAILS(open("../../../nse/secret", O_RDONLY), ENOENT);
    int fd = open("/b", O_RDONLY | O_DIRECTORY);
    FAILS(openat(fd, "../secret", O_RDONLY), ENOENT);
    FAILS(openat(fd, "../../nse/secret", O_RDONLY), ENOENT);
    char b[256]; CHECK(getcwd(b, sizeof b) && !strcmp(b, "/b"), "cwd %s", b);
    WORKS(unlink("/b/up")); WORKS(unlink("/b/up2"));
    /* a directory renamed away under a task that is in it */
    WORKS(mkdir("/b/x", 0755)); WORKS(mkdir("/b/x/y", 0755)); WORKS(chdir("/b/x/y"));
    WORKS(rename("/b/x/y", "/b/y"));
    FAILS(open("../../../../nse/secret", O_RDONLY), ENOENT);
    FAILS(open("../../../secret", O_RDONLY), ENOENT);
    WORKS(chdir("/")); WORKS(rmdir("/b/y")); WORKS(rmdir("/b/x"));
    /* proc is not there any more, and nothing else of the old root */
    CHECK(!exists("/proc") && !exists("/nse") && !exists("/old/nse"), "old root visible");
}

static void t_chroot(void) {
    WORKS(symlink("../secret", "/nse/open/up"));
    int out = open("/nse", O_RDONLY | O_DIRECTORY);
    WORKS(chroot("/nse/open"));
    FAILS(open("/up", O_RDONLY), ENOENT);
    FAILS(open("../secret", O_RDONLY), ENOENT);
    FAILS(open("/../../nse/secret", O_RDONLY), ENOENT);
    WORKS(unlink("/up"));
    CHECK(faccessat(out, "secret", R_OK, 0) == 0, "a descriptor still works");
    user();
    FAILS(chroot("/"), EPERM);
    FAILS(unshare(CLONE_NEWUSER), EPERM);
    FAILS(unshare(CLONE_NEWUSER | CLONE_NEWNS), EPERM);
}

static void t_chroot_ns(void) {
    sandbox();
    WORKS(mount("t", "/nse/mask", "tmpfs", 0, 0));
    CHECK(!exists("/nse/mask/hidden"), "not masked");
    WORKS(chroot("/nse"));
    CHECK(exists("/open"), "chroot does not work");
    CHECK(!exists("/mask/hidden"), "chroot shows what a mount masks");
    CHECK(!exists("/cover/hidden"), "chroot shows what root's mount covers");
    FAILS(open("/../nse/secret", O_RDONLY), ENOENT);
}

static void t_readonly(void) {
    int own = open("/nse/ro/f", O_RDONLY); close(own);
    sandbox();
    WORKS(setxattr("/nse/ro/f", "user.a", "1", 1, 0));
    WORKS(bind_("/nse/ro", "/nse/ro", 0));
    int w = open("/nse/ro/f", O_WRONLY);
    FAILS(remount_ro("/nse/ro"), EBUSY);
    close(w);
    WORKS(remount_ro("/nse/ro"));
    CHECK(has("/nse/ro/f", "data"), "cannot read");
    FAILS(open("/nse/ro/f", O_WRONLY), EROFS);
    FAILS(open("/nse/ro/f", O_RDWR), EROFS);
    FAILS(open("/nse/ro/f", O_RDONLY | O_TRUNC), EROFS);
    FAILS(open("/nse/ro/new", O_WRONLY | O_CREAT, 0644), EROFS);
    FAILS(unlink("/nse/ro/f"), EROFS);
    FAILS(rename("/nse/ro/f", "/nse/ro/g"), EROFS);
    FAILS(rename("/nse/ro/f", "/nse/open/g"), EXDEV);
    FAILS(rename("/nse/open/mine", "/nse/ro/g"), EXDEV);
    FAILS(mkdir("/nse/ro/d2", 0755), EROFS);
    FAILS(rmdir("/nse/ro/d"), EROFS);
    FAILS(chmod("/nse/ro/f", 0600), EROFS);
    FAILS(chown("/nse/ro/f", 0, 0), EROFS);
    FAILS(utimensat(AT_FDCWD, "/nse/ro/f", 0, 0), EROFS);
    FAILS(truncate("/nse/ro/f", 0), EROFS);
    FAILS(setxattr("/nse/ro/f", "user.b", "1", 1, 0), EROFS);
    FAILS(removexattr("/nse/ro/f", "user.a"), EROFS);
    FAILS(link("/nse/ro/f", "/nse/ro/l"), EROFS);
    FAILS(link("/nse/ro/f", "/nse/open/l"), EXDEV);
    FAILS(symlink("f", "/nse/ro/s"), EROFS);
    FAILS(mknod("/nse/ro/n", S_IFREG | 0644, 0), EROFS);
    FAILS(access("/nse/ro/f", W_OK), EROFS);
    WORKS(access("/nse/ro/f", R_OK));
    int s = socket(AF_UNIX, SOCK_STREAM, 0);
    struct sockaddr_un a = {AF_UNIX, "/nse/ro/sock"}; FAILS(bind(s, (void *)&a, sizeof a), EROFS);
    int fd = open("/nse/ro/f", O_RDONLY);
    FAILS(fchmod(fd, 0600), EROFS); FAILS(fchown(fd, 0, 0), EROFS); FAILS(futimens(fd, 0), EROFS);
    FAILS(fsetxattr(fd, "user.b", "1", 1, 0), EROFS); FAILS(fremovexattr(fd, "user.a"), EROFS);
    FAILS(ftruncate(fd, 0), EINVAL);
    char p[64]; snprintf(p, sizeof p, "/proc/self/fd/%d", fd); FAILS(open(p, O_WRONLY), EROFS);
    void *m = mmap(0, 4096, PROT_READ, MAP_SHARED, fd, 0); CHECK(m != MAP_FAILED, "mmap");
    FAILS(mprotect(m, 4096, PROT_READ | PROT_WRITE), EACCES);
    int dir = open("/nse/ro", O_RDONLY | O_DIRECTORY);
    FAILS(openat(dir, "new", O_WRONLY | O_CREAT, 0644), EROFS); FAILS(unlinkat(dir, "f", 0), EROFS); FAILS(mkdirat(dir, "n", 0755), EROFS);
    struct statvfs v; CHECK(statvfs("/nse/ro", &v) == 0 && v.f_flag & ST_RDONLY, "statvfs");
    CHECK(has("/proc/self/mounts", "/nse/ro tnuramfs ro") || has("/proc/self/mounts", "/nse/ro ext3 ro"), "not in /proc/mounts");
    /* the same files elsewhere stay writable; its maker may undo it */
    WORKS(bind_("/nse/ro", "/mnt", 0)); FAILS(open("/mnt/f", O_WRONLY), EROFS);
    WORKS(umount("/mnt"));
    /* ... but not a namespace inside */
    pid_t c = fork();
    if (!c) {
        bad = 0;
        WORKS(unshare(CLONE_NEWUSER | CLONE_NEWNS)); maps("0 0 1", "0 0 1");
        FAILS(mount("none", "/nse/ro", 0, MS_REMOUNT | MS_BIND, 0), EPERM);
        FAILS(umount2("/nse/ro", MNT_DETACH), EINVAL);
        WORKS(bind_("/nse/ro", "/mnt", 0));
        FAILS(mount("none", "/mnt", 0, MS_REMOUNT | MS_BIND, 0), EPERM);
        FAILS(open("/mnt/f", O_WRONLY), EROFS);
        _exit(bad);
    }
    int st; waitpid(c, &st, 0); CHECK(st == 0, "%d attacks from a nested namespace", WEXITSTATUS(st));
    close(fd); close(dir); munmap(m, 4096);
    WORKS(mount("none", "/nse/ro", 0, MS_REMOUNT | MS_BIND, 0));
    WORKS(open("/nse/ro/f", O_WRONLY));
    FAILS(mount("none", "/nse/ro/d", 0, MS_REMOUNT | MS_BIND, 0), EINVAL);
}

/* read-only binds outside of any namespace */
static void t_global_ro(void) {
    WORKS(bind_("/nse/ro", "/nse/bind", 0));
    int w = open("/nse/bind/f", O_WRONLY); FAILS(remount_ro("/nse/bind"), EBUSY); close(w);
    WORKS(remount_ro("/nse/bind"));
    FAILS(open("/nse/bind/f", O_WRONLY), EROFS); FAILS(unlink("/nse/bind/f"), EROFS); FAILS(mkdir("/nse/bind/n", 0755), EROFS);
    WORKS(chdir("/nse/bind")); FAILS(open("f", O_RDWR), EROFS); FAILS(chmod("f", 0600), EROFS); WORKS(chdir("/"));
    WORKS(symlink("/nse/bind/f", "/nse/open/l")); FAILS(open("/nse/open/l", O_WRONLY), EROFS); WORKS(unlink("/nse/open/l"));
    WORKS(open("/nse/ro/f", O_WRONLY));
    CHECK(has("/proc/mounts", " /nse/bind "), "/proc/mounts");
    FAILS(rmdir("/nse/bind"), EBUSY); FAILS(rename("/nse/bind", "/nse/b2"), EBUSY);
    WORKS(umount("/nse/bind")); FAILS(umount("/nse/bind"), EINVAL);
    WORKS(rmdir("/nse/bind")); WORKS(mkdir("/nse/bind", 0755));
}

/* what tuxjail does: the system bound into a directory, then chroot */
static void t_jail(void) {
    mkdir("/nse/jail/sys", 0755); mkdir("/nse/jail/dev", 0755); mkdir("/nse/jail/proc", 0755); mkdir("/nse/jail/host", 0755); mkdir("/nse/jail/ro", 0755);
    WORKS(bind_("/dev", "/nse/jail/dev", 1)); WORKS(bind_("/", "/nse/jail/host", 1)); WORKS(mount("proc", "/nse/jail/proc", "proc", 0, 0));
    WORKS(bind_("/nse/ro", "/nse/jail/ro", 0)); WORKS(remount_ro("/nse/jail/ro"));
    FAILS(bind_("/nse/open", "/proc/self/fd", 0), ENOENT); /* nothing is mounted on what comes and goes */
    pid_t c = fork();
    if (!c) {
        bad = 0;
        WORKS(chroot("/nse/jail")); user();
        CHECK(exists("/dev/null") && exists("/proc/self/status") && exists("/host/nse/open/mine"), "jail");
        CHECK(has("/proc/mounts", " /dev ") && has("/proc/mounts", " /ro ") && !has("/proc/mounts", "/nse/jail/"), "/proc/mounts");
        FAILS(open("/ro/f", O_WRONLY), EROFS); FAILS(open("/host/nse/jail/ro/f", O_WRONLY), EROFS);
        FAILS(open("/host/../../nse/secret", O_RDONLY), ENOENT);
        char b[64]; WORKS(chdir("/host/nse")); CHECK(getcwd(b, sizeof b) && !strcmp(b, "/host/nse"), "%s", b);
        WORKS(put("open/injail", "x")); WORKS(unlink("/host/nse/open/injail"));
        CHECK(probe("/host/nse/suid") != 0, "the probe reads /nse, which is not there");
        _exit(bad);
    }
    int st; waitpid(c, &st, 0); CHECK(st == 0, "%d failed inside", WEXITSTATUS(st));
    c = fork(); /* and all of it seen from a sandbox */
    if (!c) { sandbox(); FAILS(open("/nse/jail/ro/f", O_WRONLY), EROFS); FAILS(open("/nse/jail/host/nse/jail/ro/f", O_WRONLY), EROFS); _exit(bad); }
    waitpid(c, &st, 0); CHECK(st == 0, "%d failed in a sandbox", WEXITSTATUS(st));
    WORKS(umount("/nse/jail/ro")); WORKS(umount("/nse/jail/proc")); WORKS(umount("/nse/jail/host")); WORKS(umount("/nse/jail/dev"));
}

static void t_covered(void) {
    CHECK(!exists("/nse/cover/hidden"), "fixture");
    sandbox();
    FAILS(umount("/nse/cover"), EINVAL);
    FAILS(umount2("/nse/cover", MNT_DETACH), EINVAL);
    FAILS(umount2("/proc", MNT_DETACH), EINVAL);
    FAILS(umount2("/", MNT_DETACH), EINVAL);
    FAILS(mount("/nse/cover", "/mnt", 0, MS_MOVE, 0), EINVAL);
    FAILS(bind_("/", "/mnt", 0), EINVAL);
    FAILS(bind_("/nse", "/mnt", 0), EINVAL);
    WORKS(bind_("/nse", "/mnt", 1));
    CHECK(exists("/mnt/open") && !exists("/mnt/cover/hidden"), "rbind uncovers");
    FAILS(umount2("/mnt/cover", MNT_DETACH), EINVAL);
    WORKS(umount2("/mnt", MNT_DETACH));
    /* one of our own on top comes off again, root's stays */
    WORKS(mount("t", "/nse/cover", "tmpfs", 0, 0)); WORKS(put("/nse/cover/ours", "x"));
    WORKS(umount("/nse/cover")); CHECK(!exists("/nse/cover/ours") && !exists("/nse/cover/hidden"), "uncovered");
    FAILS(umount("/nse/cover"), EINVAL);
    CHECK(!exists("/proc/1/root/nse/cover/hidden") && !exists("/proc/self/root/nse/cover/hidden"), "through /proc");
    /* a new proc shows no more than the one there is */
    WORKS(bind_("/dev/null", "/proc/version", 0));
    pid_t c = fork();
    if (!c) { WORKS(unshare(CLONE_NEWUSER | CLONE_NEWNS)); maps("0 0 1", "0 0 1"); FAILS(mount("proc", "/mnt", "proc", 0, 0), EPERM); _exit(bad); }
    int st; waitpid(c, &st, 0); CHECK(st == 0, "proc unmasked");
    FAILS(mount("d", "/mnt", "devtmpfs", 0, 0), EPERM);
    FAILS(mount("/dev/sda", "/mnt", "ext2", 0, 0), EPERM);
    /* (allowed, but not without directories) */
    FAILS(mount("o", "/mnt", "overlay", 0, 0), EINVAL);
    FAILS(mount("o", "/mnt", "cgroup2", 0, 0), EPERM);
    /* what programs for containers ask for; only a mount can be shared */
    WORKS(mount("none", "/", 0, MS_SHARED | MS_REC, 0));
    FAILS(mount("none", "/nse", 0, MS_SHARED, 0), EINVAL);
}

static void t_magic(void) {
    WORKS(unshare(CLONE_NEWNS)); /* somebody's private tmpfs */
    WORKS(mount("t", "/nse/jail", "tmpfs", 0, 0)); WORKS(put("/nse/jail/private", "x"));
    user();
    char b[64];
    for (int i = 0; i < 40; i++) {
        snprintf(b, sizeof b, "/\001ns/%d/private", i); CHECK(!exists(b), "%d", i);
        snprintf(b, sizeof b, "/tmp/../\001ns/%d/private", i); CHECK(!exists(b), "%d", i);
    }
    /* the ways around a check of the path itself: a relative link, "/" bound */
    int seen = 0;
    for (int i = 0; i < 300; i++) {
        snprintf(b, sizeof b, "../../\001ns/%d/private", i); unlink("/nse/open/m");
        if (symlink(b, "/nse/open/m") == 0 && exists("/nse/open/m")) seen = 1;
    }
    CHECK(!seen, "through a relative symlink"); unlink("/nse/open/m");
    pid_t c = fork();
    if (!c) {
        seen = 0; WORKS(unshare(CLONE_NEWUSER | CLONE_NEWNS)); maps("0 1000 1", "0 1000 1"); WORKS(bind_("/", "/mnt", 1));
        for (int i = 0; i < 300; i++) { snprintf(b, sizeof b, "/mnt/\001ns/%d/private", i); if (exists(b)) seen = 1; }
        CHECK(exists("/mnt/nse/open"), "not bound"); _exit(seen ? 1 : bad ? 2 : 0);
    }
    int st; waitpid(c, &st, 0); CHECK(st == 0, "through / bound elsewhere: %d", WEXITSTATUS(st));
    WORKS(symlink("/\001ns/1", "/nse/open/m")); CHECK(!exists("/nse/open/m"), "symlink"); unlink("/nse/open/m");
    FAILS(chdir("/\001ns"), ENOENT);
    WORKS(mkdir("/nse/open/\001ns", 0755)); WORKS(rmdir("/nse/open/\001ns")); /* a name like any other */
}

static int send_fd(int s, int fd) {
    char c = 'x', b[CMSG_SPACE(sizeof fd)] = {0}; struct iovec v = {&c, 1};
    struct msghdr m = {.msg_iov = &v, .msg_iovlen = 1, .msg_control = b, .msg_controllen = sizeof b};
    struct cmsghdr *h = CMSG_FIRSTHDR(&m); h->cmsg_level = SOL_SOCKET; h->cmsg_type = SCM_RIGHTS; h->cmsg_len = CMSG_LEN(sizeof fd);
    memcpy(CMSG_DATA(h), &fd, sizeof fd);
    return sendmsg(s, &m, 0) == 1 ? 0 : -1;
}
static int recv_fd(int s) {
    char c, b[CMSG_SPACE(sizeof(int))]; struct iovec v = {&c, 1}; int fd = -1;
    struct msghdr m = {.msg_iov = &v, .msg_iovlen = 1, .msg_control = b, .msg_controllen = sizeof b};
    if (recvmsg(s, &m, 0) < 1) return -1;
    struct cmsghdr *h = CMSG_FIRSTHDR(&m); if (h) memcpy(&fd, CMSG_DATA(h), sizeof fd);
    return fd;
}

/* root works with a directory a sandbox gave it: that very directory */
static void t_dirfd(void) {
    int s[2]; char c;
    if (socketpair(AF_UNIX, SOCK_STREAM, 0, s)) return;
    pid_t p = fork();
    if (!p) {
        bad = 0; sandbox();
        WORKS(mount("t", "/etc", "tmpfs", 0, 0)); WORKS(put("/etc/passwd", "sandbox")); WORKS(mkdir("/etc/sub", 0755));
        send_fd(s[1], open("/etc", O_RDONLY | O_DIRECTORY)); send_fd(s[1], open("/etc/sub", O_RDONLY | O_DIRECTORY));
        int fd = recv_fd(s[1]); /* and the other way: root's /etc */
        int f = openat(fd, "passwd", O_RDONLY); char b[8] = ""; (void)!read(f, b, 5);
        CHECK(!strcmp(b, "root:"), "root's /etc is '%s' here", b);
        FAILS(openat(fd, "../nse/rootonly", O_RDONLY), ENOENT);
        FAILS(openat(fd, "shadow", O_RDONLY), EACCES);
        char q[64]; snprintf(q, sizeof q, "/proc/self/fd/%d", fd);
        FAILS(bind_(q, "/mnt", 0), EINVAL);
        (void)!write(s[1], "x", 1); (void)!read(s[1], &c, 1);
        _exit(bad);
    }
    int d = recv_fd(s[0]), e = recv_fd(s[0]);
    char b[256] = ""; int f = openat(d, "passwd", O_RDONLY); (void)!read(f, b, 7); close(f);
    CHECK(!strcmp(b, "sandbox"), "root opened its own file instead: '%s'", b);
    char q[64]; snprintf(q, sizeof q, "/proc/self/fd/%d/passwd", d); CHECK(has(q, "sandbox"), "through /proc/self/fd");
    snprintf(q, sizeof q, "/proc/self/fd/%d/../../etc/passwd", e); CHECK(!has(q, "root:"), "'..' through /proc/self/fd");
    snprintf(q, sizeof q, "/dev/fd/%d/passwd", d); CHECK(!has(q, "root:"), "through /dev/fd");
    WORKS(unlinkat(d, "passwd", 0)); CHECK(exists("/etc/passwd"), "root removed the real /etc/passwd!");
    f = openat(e, "../../etc/passwd", O_RDONLY); b[0] = 0; if (f >= 0) (void)!read(f, b, 7);
    CHECK(strncmp(b, "root:", 5), "'..' of a foreign directory leads into our tree");
    WORKS(fchdir(e)); CHECK(syscall(SYS_getcwd, b, sizeof b) > 0 && b[0] == '(', "cwd '%s'", b);
    WORKS(put("here", "x")); CHECK(faccessat(e, "here", F_OK, 0) == 0, "relative to the foreign cwd"); WORKS(chdir("/"));
    send_fd(s[0], open("/etc", O_RDONLY | O_DIRECTORY)); (void)!read(s[0], &c, 1); (void)!write(s[0], "x", 1);
    int st; waitpid(p, &st, 0); CHECK(st == 0, "%d failed inside", WEXITSTATUS(st));
}

/* a volume on a block device ($NSE_DEV, mounted on $NSE_MNT) and namespaces */
static void t_volume(void) {
    const char *dev = getenv("NSE_DEV"), *at = getenv("NSE_MNT");
    if (!dev || !at) return;
    char f[256]; snprintf(f, sizeof f, "%s/ns_escape", at);
    pid_t p = fork();
    if (!p) {
        bad = 0; WORKS(unshare(CLONE_NEWNS));
        CHECK(exists(f), "not inherited");
        /* mounted already: the same volume again, but not as another type */
        FAILS(mount(dev, "/mnt", "vfat", MS_RDONLY, 0), EBUSY); FAILS(mount(dev, at, "ext2", MS_RDONLY, 0), EBUSY);
        FAILS(mount(dev, "/mnt", "ext2", MS_RDONLY, 0), EBUSY); /* (writable already) */
        WORKS(mount(dev, "/mnt", "ext2", 0, 0)); CHECK(exists("/mnt/ns_escape"), "another volume"); WORKS(umount("/mnt"));
        WORKS(chdir(at)); FAILS(umount(at), EBUSY); WORKS(chdir("/"));
        WORKS(umount(at)); CHECK(!exists(f), "umount left it mounted"); FAILS(umount2(at, MNT_DETACH), EINVAL);
        CHECK(!has("/proc/mounts", dev), "still in /proc/mounts");
        _exit(bad);
    }
    int st; waitpid(p, &st, 0); CHECK(st == 0, "%d failed inside", WEXITSTATUS(st));
    CHECK(exists(f), "gone outside too");
    p = fork();
    if (!p) { sandbox(); bad = 0; FAILS(umount2(at, MNT_DETACH), EINVAL); CHECK(exists(f), "x"); _exit(bad); }
    waitpid(p, &st, 0); CHECK(st == 0, "a sandbox unmounted it");
}

/* mountinfo and mounts list the same */
static void same_lists(void) {
    char a[256][200], line[1024], p[200]; int n = 0, m = 0;
    FILE *f = fopen("/proc/self/mounts", "r"); if (!f) { CHECK(0, "mounts"); return; }
    while (n < 256 && fgets(line, sizeof line, f)) if (sscanf(line, "%*s %199s", a[n]) == 1) n++;
    fclose(f);
    f = fopen("/proc/self/mountinfo", "r"); if (!f) { CHECK(0, "mountinfo"); return; }
    while (fgets(line, sizeof line, f)) if (sscanf(line, "%*s %*s %*s %*s %199s", p) == 1) { CHECK(m < n && !strcmp(p, a[m]), "%s", p); m++; }
    fclose(f);
    CHECK(n == m && n > 3, "%d and %d", n, m);
}
static void t_lists(void) { same_lists(); CHECK(has("/proc/mounts", " /nse/cover "), "root's mount"); sandbox(); WORKS(mount("t", "/mnt", "tmpfs", 0, 0)); same_lists(); CHECK(has("/proc/self/mountinfo", " /mnt rw"), "ours"); }

/* deep trees and many mounts are only memory */
static void t_limits(void) {
    sandbox();
    WORKS(mount("t", "/mnt", "tmpfs", 0, 0)); WORKS(chdir("/mnt"));
    int i;
    for (i = 0; i < 1500; i++) if (mkdir("d", 0755) || chdir("d")) break;
    CHECK(i == 1500, "depth %d: %s", i, strerror(errno));
    WORKS(chdir("/")); WORKS(umount2("/mnt", MNT_DETACH));
    for (i = 0; i < 5000; i++) if (mount("t", "/mnt", "tmpfs", 0, 0)) break;
    CHECK(i > 1000 && i < 5000 && errno == ENOSPC, "%d mounts: %s", i, strerror(errno));
    for (i = 1; i < 40; i++) if (unshare(CLONE_NEWUSER) || maps("0 0 1", "0 0 1")) break;
    CHECK(i == 33 && errno == ENOSPC, "%d nested: %s", i, strerror(errno));
}

/* ------------------------------------------------------------ semantics */

static int closer(void *a) { close(*(int *)a); return 0; }
static int unsharer(void *a) { if (unshare(CLONE_FILES)) return 1; close(*(int *)a); return 0; }
static void *idle(void *a) { (void)a; pause(); return 0; }
static char stack[65536] __attribute__((aligned(16)));

static void t_flags(void) {
    int fd = open("/dev/null", O_RDONLY), st;
    FAILS(syscall(SYS_setns, fd, 0), EINVAL); FAILS(syscall(SYS_setns, 99, 0), EBADF);
    int f[] = {1, 0x40000}; /* no flag at all */
    for (unsigned i = 0; i < sizeof f / sizeof *f; i++) { FAILS(unshare(f[i]), EINVAL); FAILS(unshare(f[i] | CLONE_NEWNS), EINVAL); }
    FAILS(syscall(SYS_clone, CLONE_NEWPID | CLONE_PARENT | SIGCHLD, 0, 0, 0, 0), EINVAL);
    FAILS(syscall(SYS_clone, CLONE_NEWNS | CLONE_FS | SIGCHLD, 0, 0, 0, 0), EINVAL);
    waitpid(clone(unsharer, stack + sizeof stack, CLONE_FILES | SIGCHLD, &fd), &st, 0);
    CHECK(st == 0 && fcntl(fd, F_GETFD) == 0, "unshare(CLONE_FILES) shares");
    waitpid(clone(closer, stack + sizeof stack, CLONE_FILES | SIGCHLD, &fd), &st, 0);
    FAILS(fcntl(fd, F_GETFD), EBADF);
    pthread_t t; pthread_create(&t, 0, idle, 0);
    FAILS(unshare(CLONE_NEWUSER), EINVAL); FAILS(unshare(CLONE_VM), EINVAL);
}

static void t_signals(void) {
    sigset_t s, p; sigemptyset(&s); sigaddset(&s, SIGCHLD); sigaddset(&s, SIGUSR1); sigprocmask(SIG_BLOCK, &s, 0);
    int fd = signalfd(-1, &s, SFD_NONBLOCK);
    raise(SIGCHLD); raise(SIGUSR1);
    sigpending(&p); CHECK(sigismember(&p, SIGCHLD) && sigismember(&p, SIGUSR1), "blocked signals are not pending");
    signal(SIGCHLD, SIG_DFL); signal(SIGUSR1, SIG_DFL);
    sigpending(&p); CHECK(!sigismember(&p, SIGCHLD), "SIG_DFL keeps a pending SIGCHLD"); CHECK(sigismember(&p, SIGUSR1), "SIG_DFL drops SIGUSR1");
    signal(SIGUSR1, SIG_IGN); sigpending(&p); CHECK(!sigismember(&p, SIGUSR1), "SIG_IGN");
    struct signalfd_siginfo i; FAILS(read(fd, &i, sizeof i), EAGAIN);
}

static void t_prctl(void) {
    FAILS(prctl(40000, 1, 0, 0, 0), EINVAL);
    WORKS(prctl(PR_SET_TIMERSLACK, 1, 0, 0, 0)); CHECK(prctl(PR_GET_TIMERSLACK, 0, 0, 0, 0) == 1, "timerslack");
    WORKS(prctl(PR_SET_TIMERSLACK, 0, 0, 0, 0)); CHECK(prctl(PR_GET_TIMERSLACK, 0, 0, 0, 0) == 50000, "timerslack, back to the usual");
    WORKS(prctl(PR_SET_DUMPABLE, 0, 0, 0, 0)); CHECK(prctl(PR_GET_DUMPABLE, 0, 0, 0, 0) == 0, "dumpable");
    int v = 0; WORKS(prctl(PR_SET_CHILD_SUBREAPER, 1, 0, 0, 0)); WORKS(prctl(PR_GET_CHILD_SUBREAPER, &v)); CHECK(v == 1, "subreaper");
    int p[2]; (void)!pipe(p);
    pid_t c = fork(), g = 0, o = 0;
    if (!c) {
        g = fork();
        if (!g) { prctl(PR_SET_PDEATHSIG, SIGTERM); g = getpid(); (void)!write(p[1], &g, sizeof g); pause(); _exit(0); }
        usleep(200000); /* its request is made */
        pid_t h = fork(); if (!h) { usleep(300000); h = getppid(); (void)!write(p[1], &h, sizeof h); _exit(7); }
        _exit(0);
    }
    waitpid(c, 0, 0); (void)!read(p[0], &g, sizeof g);
    int st; CHECK(waitpid(g, &st, 0) == g && WIFSIGNALED(st) && WTERMSIG(st) == SIGTERM, "no signal at the parent's death: %x", st);
    (void)!read(p[0], &o, sizeof o); CHECK(o == getpid(), "orphan went to %d", o);
    CHECK(wait(&st) > 0 && WEXITSTATUS(st) == 7, "orphan not waited for");
}

/* ------------------------------------------------------------ what bubblewrap does */

static void t_sandbox(void) {
    user();
    pid_t c = syscall(SYS_clone, CLONE_NEWUSER | CLONE_NEWNS | SIGCHLD, 0, 0, 0, 0);
    if (c) { int st; waitpid(c, &st, 0); CHECK(st == 0, "%d failed", WEXITSTATUS(st)); return; }
    bad = 0;
    CHECK(maps("1000 1000 1", "1000 1000 1") == 0, "maps");
    CHECK(getuid() == U && getgid() == U, "ids");
    WORKS(mount(0, "/", 0, MS_SILENT | MS_SLAVE | MS_REC, 0));
    WORKS(mount("tmpfs", "/tmp", "tmpfs", MS_NODEV | MS_NOSUID, 0));
    WORKS(chdir("/tmp")); WORKS(mkdir("newroot", 0755)); WORKS(bind_("newroot", "newroot", 1)); WORKS(mkdir("oldroot", 0755));
    WORKS(syscall(SYS_pivot_root, "/tmp", "oldroot")); WORKS(chdir("/"));
    WORKS(bind_("/oldroot/", "/newroot/", 1));
    WORKS(mount("none", "/newroot/", 0, MS_REMOUNT | MS_BIND | MS_RDONLY | MS_NOSUID | MS_NODEV, 0));
    WORKS(mount("tmpfs", "/newroot/mnt", "tmpfs", MS_NOSUID | MS_NODEV, "mode=0755"));
    WORKS(mkdir("/newroot/mnt/dev", 0755)); WORKS(mkdir("/newroot/mnt/proc", 0755));
    WORKS(put("/newroot/mnt/dev/null", "")); WORKS(bind_("/oldroot/dev/null", "/newroot/mnt/dev/null", 0));
    WORKS(mount("proc", "/newroot/mnt/proc", "proc", MS_NOSUID | MS_NOEXEC | MS_NODEV, 0));
    WORKS(mount("oldroot", "oldroot", 0, MS_REC | MS_PRIVATE | MS_SILENT, 0)); WORKS(umount2("oldroot", MNT_DETACH));
    int old = open("/", O_DIRECTORY | O_RDONLY);
    WORKS(chdir("/newroot")); WORKS(syscall(SYS_pivot_root, ".", "."));
    WORKS(fchdir(old)); WORKS(umount2(".", MNT_DETACH)); WORKS(chdir("/")); close(old);
    char b[64]; CHECK(getcwd(b, sizeof b) && !strcmp(b, "/"), "cwd %s", b);
    CHECK(exists("/nse/open") && exists("/mnt/proc/self/status") && !exists("/newroot") && !exists("/oldroot"), "wrong root");
    CHECK(!exists("/nse/cover/hidden"), "uncovered");
    WORKS(set("/mnt/dev/null", "x")); WORKS(put("/mnt/file", "x"));
    FAILS(open("/nse/open/mine", O_WRONLY), EROFS); FAILS(open("/nse/open/n", O_WRONLY | O_CREAT, 0644), EROFS);
    FAILS(umount2("/proc", MNT_DETACH), EINVAL);
    CHECK(probe("/nse/suid") != 0, "set-user-id");
    CHECK(has("/mnt/proc/self/mountinfo", " / / ro,nosuid,nodev"), "mountinfo");
    same_lists();
    _exit(bad);
}

int main(int argc, char **argv) {
    if (argc > 1 && !strcmp(argv[1], "probe")) return open("/nse/rootonly", O_RDONLY) >= 0 || (getegid() == 0 && open("/nse/grouponly", O_RDONLY) >= 0) ? 0 : 1;
    setvbuf(stdout, 0, _IOLBF, 0);
    if (geteuid()) { printf("run it as root\n"); return 2; }
    umask(0);
    if (mkdir("/nse", 0755)) { printf("/nse exists: run it once per boot\n"); return 2; }
    const char *d[] = {"open", "ro", "ro/d", "jail", "mask", "cover", "bind"};
    for (unsigned i = 0; i < sizeof d / sizeof *d; i++) { char p[64]; snprintf(p, sizeof p, "/nse/%s", d[i]); mkdir(p, i < 3 ? 0777 : 0755); }
    put("/nse/secret", "outside"); put("/nse/ro/f", "data"); put("/nse/mask/hidden", "x"); put("/nse/cover/hidden", "x");
    put("/nse/open/mine", "x"); chown("/nse/open/mine", U, U); chown("/nse/ro/f", U, U); chown("/nse/ro", U, U); chown("/nse/mask", U, U);
    put("/nse/rootonly", "x"); chmod("/nse/rootonly", 0600); put("/nse/grouponly", "x"); chmod("/nse/grouponly", 0640);
    int in = open("/proc/self/exe", O_RDONLY), a = open("/nse/suid", O_WRONLY | O_CREAT, 0755), b = open("/nse/sgid", O_WRONLY | O_CREAT, 0755);
    static char buf[65536]; ssize_t n;
    while ((n = read(in, buf, sizeof buf)) > 0) { (void)!write(a, buf, n); (void)!write(b, buf, n); }
    close(in); close(a); close(b); chmod("/nse/suid", 04755); chmod("/nse/sgid", 02755);
    if (mount("t", "/nse/cover", "tmpfs", 0, 0)) { perror("mount"); return 2; }

    run("setuid", t_setuid); run("nonewprivs", t_nnp); run("ids", t_ids); run("maps", t_maps); run("caps", t_caps);
    run("owner", t_owner); run("symlink", t_symlink); run("chroot", t_chroot); run("chroot-ns", t_chroot_ns); run("readonly", t_readonly);
    run("global-ro", t_global_ro); run("jail", t_jail); run("covered", t_covered); run("magic", t_magic); run("dirfd", t_dirfd); run("volume", t_volume);
    run("lists", t_lists); run("limits", t_limits); run("flags", t_flags); run("signals", t_signals); run("prctl", t_prctl); run("sandbox", t_sandbox);

    umount("/nse/cover");
    printf("ns_escape: %d checks, %d failed\n", count, bad);
    return bad != 0;
}
