/* Calls that came to Linux late: clone3, mseal, *xattrat, cachestat, ... Every
 * line says what was expected; "newer: N wrong" at the end. Runs on Linux too. */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <sched.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/uio.h>
#include <sys/wait.h>
#include <unistd.h>

static int wrong;
#define IS(what, got, want) do { errno = 0; long g_ = (long)(got); int e_ = errno; long w_ = (long)(want); \
    if (g_ == -1 && w_ < 0) g_ = -e_; if (g_ != w_) { wrong++; printf("WRONG %s: %ld (errno %d), expected %ld\n", what, g_, e_, w_); } else printf("ok    %s\n", what); } while (0)

struct args { uint64_t flags, pidfd, child, parent, sig, stack, size, tls, set_tid, set_tids, cgroup; };
static long clone3(struct args *a, size_t n) { return syscall(435, a, n); }
static void nothing(int s) { (void)s; }
struct xa { uint64_t value; uint32_t size, flags; };

int main(void) {
    int st, pidfd = -1, tid = 0;
    /* clone3 */
    struct args a = { .sig = SIGCHLD };
    long p = clone3(&a, sizeof a);
    if (p == 0) _exit(7);
    IS("clone3 as fork", waitpid(p, &st, 0) == p && WEXITSTATUS(st) == 7, 1);
    a = (struct args){ .flags = 0x1000 | 0x100000, .pidfd = (uintptr_t)&pidfd, .parent = (uintptr_t)&tid, .sig = SIGCHLD };
    p = clone3(&a, sizeof a);
    if (p == 0) { pause(); _exit(0); }
    IS("clone3 pidfd and parent_tid", pidfd >= 0 && tid == p, 1);
    IS("process_mrelease of one that lives", syscall(448, pidfd, 0), -EINVAL);
    IS("pidfd_send_signal", syscall(424, pidfd, SIGKILL, 0, 0), 0);
    waitpid(p, &st, 0);
    IS("process_mrelease of one that is gone", syscall(448, pidfd, 0), -ESRCH);
    close(pidfd);
    signal(SIGUSR1, nothing); signal(SIGUSR2, SIG_IGN);
    a = (struct args){ .flags = 1ull << 32, .sig = SIGCHLD };
    p = clone3(&a, sizeof a);
    if (p == 0) { struct sigaction s, t; sigaction(SIGUSR1, 0, &s); sigaction(SIGUSR2, 0, &t); _exit(s.sa_handler == SIG_DFL && t.sa_handler == SIG_IGN ? 3 : 4); }
    waitpid(p, &st, 0);
    IS("CLONE_CLEAR_SIGHAND", WEXITSTATUS(st), 3);
    a = (struct args){ .sig = 65 }; IS("clone3 with signal 65", clone3(&a, sizeof a), -EINVAL);
    a = (struct args){ .sig = SIGCHLD, .stack = 4096 }; IS("clone3 with half a stack", clone3(&a, sizeof a), -EINVAL);
    a = (struct args){ .flags = 17 }; IS("clone3 with the signal among the flags", clone3(&a, sizeof a), -EINVAL);
    a = (struct args){ 0 }; IS("clone3 too short", clone3(&a, 63), -EINVAL);
    char big[128] = { 0 }; big[120] = 1; IS("clone3 from the future", clone3((void *)big, 128), -E2BIG);
    IS("clone3 bad address", clone3((void *)8, sizeof a), -EFAULT);

    /* mseal */
    char *m = mmap(0, 4 * 4096, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    m[4096] = 5;
    IS("mseal", syscall(462, m + 4096, 4096, 0), 0);
    IS("munmap of a sealed page", munmap(m, 4 * 4096), -EPERM);
    IS("mprotect of a sealed page", mprotect(m + 4096, 4096, PROT_READ), -EPERM);
    IS("mprotect beside it", mprotect(m, 4096, PROT_READ), 0);
    IS("mmap over it", (long)mmap(m + 4096, 4096, PROT_READ, MAP_PRIVATE | MAP_ANONYMOUS | MAP_FIXED, -1, 0), -EPERM);
    IS("mremap of it", (long)mremap(m + 4096, 4096, 8192, MREMAP_MAYMOVE), -EPERM);
    IS("it is still there", m[4096], 5);
    IS("munmap beside it", munmap(m + 8192, 8192), 0);
    IS("mseal of nothing", syscall(462, m + 8192, 4096, 0), -ENOMEM);

    /* attributes by descriptor */
    int d = open("/tmp", O_RDONLY | O_DIRECTORY), f = openat(d, "newer.x", O_CREAT | O_RDWR | O_TRUNC, 0600);
    struct xa x = { (uintptr_t)"abc", 3, 0 };
    IS("setxattrat", syscall(463, d, "newer.x", 0, "user.one", &x, sizeof x), 0);
    char v[16] = { 0 };
    x = (struct xa){ (uintptr_t)v, sizeof v, 0 };
    IS("getxattrat on the descriptor", syscall(464, f, "", AT_EMPTY_PATH, "user.one", &x, sizeof x), 3);
    IS("its value", memcmp(v, "abc", 3), 0);
    char l[64]; IS("listxattrat", syscall(465, d, "newer.x", 0, l, sizeof l) >= 9, 1);
    IS("removexattrat", syscall(466, d, "newer.x", 0, "user.one"), 0);
    IS("getxattrat after that", syscall(464, f, "", AT_EMPTY_PATH, "user.one", &x, sizeof x), -ENODATA);

    /* what of a file is in memory */
    char page[4096]; memset(page, 1, sizeof page);
    for (int i = 0; i < 8; i++) write(f, page, sizeof page);
    uint64_t range[2] = { 0, 0 }, cs[5] = { 0 };
    IS("cachestat", syscall(451, f, range, cs, 0), 0);
    IS("pages in memory", cs[0], 8);
    range[0] = 4096; range[1] = 8192;
    syscall(451, f, range, cs, 0);
    IS("pages of a part", cs[0], 2);
    IS("cachestat with flags", syscall(451, f, range, cs, 1), -EINVAL);

    /* another part of a shared file at an address */
    page[0] = 9; pwrite(f, page, 1, 5 * 4096);
    char *s = mmap(0, 2 * 4096, PROT_READ | PROT_WRITE, MAP_SHARED, f, 0);
    IS("remap_file_pages", syscall(216, s, 4096, 0, 5, 0), 0);
    IS("it shows the other part", s[0], 9);
    IS("the rest is what it was", s[4096], 1);

    /* memory of others, nodes, keys */
    int self = syscall(434, getpid(), 0);
    char *q = mmap(0, 8192, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    q[0] = 1;
    struct iovec io = { q, 8192 };
    IS("process_madvise cold", syscall(440, self, &io, 1, 20, 0), 8192);
    IS("process_madvise with flags", syscall(440, self, &io, 1, 20, 1), -EINVAL);
    void *pages[2] = { q, q + 4096 }; int status[2] = { 77, 77 };
    IS("move_pages asks", syscall(279, 0, 2, pages, 0, status, 0), 0);
    IS("a page that is there", status[0], 0);
    IS("a page that is not", status[1], -ENOENT);
    IS("pkey_mprotect without a key", syscall(329, q, 4096, PROT_READ, -1), 0);
    IS("pkey_free of no key", syscall(331, 5), -EINVAL);

    /* old ones */
    char name[64];
    IS("sysfs knows proc", syscall(139, 2, syscall(139, 1, "proc", 0), name) == 0 && !strcmp(name, "proc"), 1);
    IS("sysfs does not know nonsense", syscall(139, 1, "nonsense", 0), -EINVAL);
    struct stat sb; stat("/", &sb); char us[32];
    IS("ustat of the root", syscall(136, sb.st_dev, us), 0);
    IS("ustat of nothing", syscall(136, 0xfffffu, us), -EINVAL);
    unlink("/tmp/newer.x");
    printf("newer: %d wrong\n", wrong);
    return wrong != 0;
}
