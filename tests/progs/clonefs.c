/* What a child of clone(2) shares: CLONE_FS (root, directory, umask) also
 * between processes, as the sandbox of Chromium needs it, and CLONE_VM with
 * CLONE_VFORK (posix_spawn hands its error over in shared memory). */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <sys/socket.h>
#include <sched.h>
#include <signal.h>
#include <spawn.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <unistd.h>
static int fails;
static void is(const char *what, int ok) { printf("clonefs: %s: %s\n", what, ok ? "ok" : "WRONG"); if (!ok) fails++; }
static char stack[2][32768] __attribute__((aligned(16)));
static volatile int shared;
static int moves(void *a) { (void)a; shared = 7; umask(031); if (chroot("/proc/self/fdinfo")) _exit(1); if (chdir("/")) _exit(2); _exit(0); }
static int alone(void *a) { (void)a; umask(05); if (chdir("/usr")) _exit(1); _exit(0); }
static int thread_like(void *a) { (void)a; if (chdir("/etc")) _exit(1); execl("/bin/true", "true", (char *)0); _exit(3); }
int main(void) {
    char b[256]; int st; struct stat s;
    setvbuf(stdout, 0, _IONBF, 0);
    chdir("/tmp"); umask(022);
    pid_t p = clone(alone, stack[0] + sizeof stack[0], SIGCHLD, 0);
    waitpid(p, &st, 0);
    is("without CLONE_FS the child is alone", !st && getcwd(b, sizeof b) && !strcmp(b, "/tmp") && umask(022) == 022);
    p = clone(thread_like, stack[0] + sizeof stack[0], CLONE_FS | CLONE_VM | CLONE_VFORK | SIGCHLD, 0);
    waitpid(p, &st, 0);
    is("chdir and exec of a CLONE_FS child", !st && getcwd(b, sizeof b) && !strcmp(b, "/etc"));
    pid_t q; char *av[] = {"nothing", 0}, *ev[] = {0};
    is("posix_spawn says that there is no program", posix_spawn(&q, "/no/such/program", 0, 0, av, ev) == ENOENT);
    p = fork();
    if (!p) {
        int proc = open("/proc", O_RDONLY | O_DIRECTORY), sv[2], pp[2];
        if (proc < 0 || socketpair(AF_UNIX, SOCK_SEQPACKET, 0, sv) || pipe(pp)) _exit(8);
        if (unshare(CLONE_NEWUSER)) _exit(9);
        p = clone(moves, stack[1] + sizeof stack[1], CLONE_FS | CLONE_VM | CLONE_VFORK | SIGCHLD, 0);
        if (waitpid(p, &st, 0) != p || st) _exit(10);
        if (shared != 7) _exit(11);
        if (umask(0) != 031) _exit(12);
        if (!stat("/proc", &s)) _exit(13);
        /* descriptors by name, from outside the new root (Chromium counts them) */
        if (fstatat(proc, "self/fd/0", &s, 0)) _exit(14);
        char name[32]; snprintf(name, sizeof name, "self/fd/%d", sv[0]);
        if (fstatat(proc, name, &s, 0) || !S_ISSOCK(s.st_mode)) _exit(15);
        snprintf(name, sizeof name, "self/fd/%d", pp[0]);
        if (fstatat(proc, name, &s, 0) || !S_ISFIFO(s.st_mode)) _exit(16);
        _exit(0);
    }
    waitpid(p, &st, 0);
    if (st) printf("status %#x\n", st);
    is("chroot by a CLONE_FS child (sandbox)", !st);
    is("the process above keeps its root", !stat("/proc", &s) && s.st_mode & S_IFDIR && !stat("/etc/passwd", &s));
    puts(fails ? "CLONEFS-FAILED" : "CLONEFS-OK");
    return fails;
}
