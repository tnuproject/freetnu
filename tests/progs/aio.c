// aio: Linux's native asynchronous I/O (io_setup and friends).
#include <errno.h>
#include <fcntl.h>
#include <linux/aio_abi.h>
#include <poll.h>
#include <pthread.h>
#include <stdio.h>
#include <string.h>
#include <sys/eventfd.h>
#include <sys/syscall.h>
#include <sys/uio.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>
static int bad;
#define T(name, cond) do { int ok_ = (cond); printf("%s: %s\n", name, ok_ ? "ok" : "FAILED"); if (!ok_) { printf("   errno %d\n", errno); bad = 1; } } while (0)
static double now(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec + t.tv_nsec / 1e9; }
static aio_context_t ends;
static volatile int got, err;
static void *waits(void *a) { struct io_event ev[4]; got = syscall(SYS_io_getevents, ends, (long)a, 4, ev, 0); err = errno; return 0; }
int main(void) {
    aio_context_t c = 0;
    T("setup", syscall(SYS_io_setup, 4, &c) == 0 && c != 0);
    T("setup with a context there", syscall(SYS_io_setup, 4, &c) == -1 && errno == EINVAL);
    T("the page libaio looks at", *(volatile unsigned *)(c + 16) == 0);
    int fd = open("/tmp/aio.tmp", O_RDWR | O_CREAT | O_TRUNC, 0600), e = eventfd(0, EFD_NONBLOCK), p[2];
    char a[] = "hello ", b[] = "world!", r[13] = {0};
    struct iocb w1 = {.aio_data = 1, .aio_lio_opcode = IOCB_CMD_PWRITE, .aio_fildes = fd, .aio_buf = (long)a, .aio_nbytes = 6, .aio_offset = 0, .aio_flags = IOCB_FLAG_RESFD, .aio_resfd = e};
    struct iovec v[2] = {{b, 3}, {b + 3, 3}};
    struct iocb w2 = {.aio_data = 2, .aio_lio_opcode = IOCB_CMD_PWRITEV, .aio_fildes = fd, .aio_buf = (long)v, .aio_nbytes = 2, .aio_offset = 6};
    struct iocb r1 = {.aio_data = 3, .aio_lio_opcode = IOCB_CMD_PREAD, .aio_fildes = fd, .aio_buf = (long)r, .aio_nbytes = 100, .aio_offset = 0};
    r1.aio_nbytes = 12;
    struct iocb *l[] = {&w1, &w2, &r1};
    T("submit", syscall(SYS_io_submit, c, 3, l) == 3);
    struct pollfd pf = {e, POLLIN, 0};
    T("the eventfd is told", poll(&pf, 1, 1000) == 1);
    struct io_event ev[8];
    T("getevents", syscall(SYS_io_getevents, c, 3, 8, ev, 0) == 3 && ev[0].data == 1 && ev[0].res == 6 && ev[1].res == 6 && ev[2].res == 12 && ev[2].obj == (long)&r1);
    T("what was read", !strcmp(r, "hello world!"));
    struct timespec t = {0, 300000000};
    double s = now();
    T("a timeout", syscall(SYS_io_getevents, c, 1, 8, ev, &t) == 0 && now() - s > 0.29 && now() - s < 0.6);
    T("no waiting", syscall(SYS_io_getevents, c, 0, 8, ev, 0) == 0);
    pipe(p);
    struct iocb x = {.aio_lio_opcode = IOCB_CMD_PREAD, .aio_fildes = p[0], .aio_buf = (long)r, .aio_nbytes = 1};
    struct iocb *lx[] = {&x};
    (void)!write(p[1], "x", 1); T("a pipe that has something", syscall(SYS_io_submit, c, 1, lx) == 1 && syscall(SYS_io_getevents, c, 1, 8, ev, 0) == 1 && ev[0].res == 1);
    struct iocb y = {.aio_lio_opcode = IOCB_CMD_PREAD, .aio_fildes = 99, .aio_buf = (long)r, .aio_nbytes = 1};
    struct iocb *ly[] = {&r1, &y};
    T("the first of two", syscall(SYS_io_submit, c, 2, ly) == 1);
    struct iocb *lf[] = {&r1, &r1, &r1, &r1};
    T("no more than asked for", syscall(SYS_io_submit, c, 4, lf) == 3 && syscall(SYS_io_submit, c, 1, lf) == -1 && errno == EAGAIN);
    if (!fork()) _exit(syscall(SYS_io_getevents, c, 0, 8, ev, 0) == -1 && errno == EINVAL ? 0 : 1);
    int st; wait(&st);
    T("a child has none of it", st == 0);
    T("destroy", syscall(SYS_io_destroy, c) == 0 && syscall(SYS_io_destroy, c) == -1);
    // a thread waits in there: a database ends it by destroying the context
    pthread_t th; ends = 0; got = 7; syscall(SYS_io_setup, 4, &ends); pthread_create(&th, 0, waits, (void *)1L); usleep(100000);
    T("waits", got == 7); syscall(SYS_io_destroy, ends); pthread_join(th, 0); T("the end wakes who waits", got == -1 && err == EINVAL);
    ends = 0; got = 7; syscall(SYS_io_setup, 4, &ends); pthread_create(&th, 0, waits, (void *)2L); usleep(100000);
    struct iocb *l1[] = {&r1}; syscall(SYS_io_submit, ends, 1, l1); usleep(100000); T("one is not two", got == 7); syscall(SYS_io_submit, ends, 1, l1); pthread_join(th, 0); T("two are", got == 2);
    unlink("/tmp/aio.tmp");
    printf("aio: exit %d\n", bad);
    return bad;
}
