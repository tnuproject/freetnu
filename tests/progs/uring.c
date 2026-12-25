// io_uring, by its system calls alone (no liburing).
#define _GNU_SOURCE
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <linux/io_uring.h>
#include <linux/time_types.h>
#include <netinet/in.h>
#include <poll.h>
#include <pthread.h>
#include <signal.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/epoll.h>
#include <sys/eventfd.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/uio.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>
static int bad;
#define T(name, c) do { if (c) printf("ok %s\n", name); else { printf("BAD %s (errno %d %s) line %d\n", name, errno, strerror(errno), __LINE__); bad++; } } while (0)
typedef struct { int fd; unsigned flags, sqm, cqm; _Atomic unsigned *sh, *st, *ch, *ct, *sf; unsigned *arr; char *cqes; struct io_uring_sqe *sq; void *m1, *m2; size_t l1, l2; unsigned tail; } R;
static int mk(R *r, unsigned n, unsigned flags, unsigned cq) {
	struct io_uring_params p; memset(&p, 0, sizeof p); p.flags = flags; p.cq_entries = cq;
	r->fd = syscall(425, n, &p); if (r->fd < 0) return -1;
	r->flags = flags; r->l1 = p.sq_off.array + p.sq_entries * 4; size_t c = p.cq_off.cqes + p.cq_entries * 16; if (c > r->l1) r->l1 = c;
	r->m1 = mmap(0, r->l1, 3, MAP_SHARED | MAP_POPULATE, r->fd, IORING_OFF_SQ_RING); r->l2 = p.sq_entries * 64; r->m2 = mmap(0, r->l2, 3, MAP_SHARED, r->fd, IORING_OFF_SQES);
	if (r->m1 == MAP_FAILED || r->m2 == MAP_FAILED) return -1;
	char *b = r->m1; r->sh = (void *)(b + p.sq_off.head); r->st = (void *)(b + p.sq_off.tail); r->sf = (void *)(b + p.sq_off.flags); r->ch = (void *)(b + p.cq_off.head); r->ct = (void *)(b + p.cq_off.tail);
	r->sqm = *(unsigned *)(b + p.sq_off.ring_mask); r->cqm = *(unsigned *)(b + p.cq_off.ring_mask); r->arr = (void *)(b + p.sq_off.array); r->cqes = b + p.cq_off.cqes; r->sq = r->m2; r->tail = 0;
	return 0;
}
static void rm(R *r) { munmap(r->m1, r->l1); munmap(r->m2, r->l2); close(r->fd); }
static struct io_uring_sqe *sqe(R *r, int op, int fd, const void *a, unsigned len, uint64_t off, uint64_t data) {
	struct io_uring_sqe *s = &r->sq[r->tail & r->sqm]; r->arr[r->tail & r->sqm] = r->tail & r->sqm; r->tail++; memset(s, 0, 64);
	s->opcode = op; s->fd = fd; s->addr = (uint64_t)(uintptr_t)a; s->len = len; s->off = off; s->user_data = data; return s;
}
static int enter(R *r, unsigned want) { unsigned n = r->tail - atomic_load(r->st); atomic_store(r->st, r->tail); return syscall(426, r->fd, n, want, want ? IORING_ENTER_GETEVENTS : 0, 0, 0); }
static int peek(R *r, struct io_uring_cqe *c) { unsigned h = atomic_load(r->ch); if (h == atomic_load(r->ct)) return 0; memcpy(c, r->cqes + (h & r->cqm) * 16, 16); atomic_store(r->ch, h + 1); return 1; }
static struct io_uring_cqe one(R *r) { struct io_uring_cqe c = { 0 }; if (peek(r, &c)) return c; if (enter(r, 1) < 0) { c.res = -9999; c.user_data = errno; return c; } if (!peek(r, &c)) c.res = -9998; return c; }
static double now(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec + t.tv_nsec / 1e9; }
static void after(int fd, const char *s, int ms) { if (!fork()) { usleep(ms * 1000); write(fd, s, strlen(s)); _exit(0); } }
static struct __kernel_timespec ms(int n) { return (struct __kernel_timespec){ n / 1000, n % 1000 * 1000000ll }; }

static void files(void) {
	printf("-- files\n"); R r; T("setup", !mk(&r, 8, 0, 0)); struct io_uring_cqe c; char b[64], b2[64];
	int s = 0; for (int i = 0; i < 40; i++) { sqe(&r, IORING_OP_NOP, -1, 0, 0, 0, 100 + i); if (enter(&r, 0) != 1) s++; c = one(&r); if (c.res || c.user_data != 100u + i) s++; } T("nop, around the ring", !s);
	unlink("/tmp/ur"); sqe(&r, IORING_OP_OPENAT, AT_FDCWD, "/tmp/ur", 0644, 0, 1)->open_flags = O_CREAT | O_RDWR; c = one(&r); int fd = c.res; T("openat", fd >= 0);
	sqe(&r, IORING_OP_WRITE, fd, "hello world", 11, 0, 2); c = one(&r); T("write", c.res == 11 && c.user_data == 2);
	struct iovec rv[2] = { { b, 5 }, { b2, 20 } }; sqe(&r, IORING_OP_READV, fd, rv, 2, 1, 3); c = one(&r); T("readv at an offset", c.res == 10 && !memcmp(b, "ello ", 5) && !memcmp(b2, "world", 5));
	sqe(&r, IORING_OP_READ, fd, b, 5, -1, 4); c = one(&r); int k = c.res == 5 && !memcmp(b, "hello", 5); sqe(&r, IORING_OP_READ, fd, b, 6, -1, 4); c = one(&r); T("read at the position", k && c.res == 6 && !memcmp(b, " world", 6));
	sqe(&r, IORING_OP_READ, 999, b, 5, 0, 5); c = one(&r); T("no such file", c.res == -EBADF); sqe(&r, IORING_OP_READ, fd, (void *)16, 5, 0, 5); c = one(&r); T("no such memory", c.res == -EFAULT);
	sqe(&r, 200, fd, 0, 0, 0, 6); c = one(&r); T("no such operation", c.res == -EINVAL);
	// a chain: write, fsync, read; then one that breaks
	sqe(&r, IORING_OP_WRITE, fd, "HELLO", 5, 0, 1)->flags = IOSQE_IO_LINK; sqe(&r, IORING_OP_FSYNC, fd, 0, 0, 0, 2)->flags = IOSQE_IO_LINK; sqe(&r, IORING_OP_READ, fd, b, 11, 0, 3); int n = enter(&r, 3);
	int o = 0; for (int i = 1; i <= 3; i++) if (peek(&r, &c) && c.user_data == (unsigned)i && c.res == (i == 2 ? 0 : i == 1 ? 5 : 11)) o++; T("chain", n == 3 && o == 3 && !memcmp(b, "HELLO world", 11));
	sqe(&r, IORING_OP_READ, fd, b, 60, 0, 1)->flags = IOSQE_IO_LINK; sqe(&r, IORING_OP_NOP, 0, 0, 0, 0, 2)->flags = IOSQE_IO_LINK; sqe(&r, IORING_OP_NOP, 0, 0, 0, 0, 3); sqe(&r, IORING_OP_NOP, 0, 0, 0, 0, 4); enter(&r, 4);
	o = 0; for (int i = 1; i <= 4; i++) if (peek(&r, &c) && c.user_data == (unsigned)i && c.res == (i == 1 ? 11 : i == 4 ? 0 : -ECANCELED)) o++; T("a short read breaks it", o == 4);
	sqe(&r, IORING_OP_READ, 999, b, 60, 0, 1)->flags = IOSQE_IO_HARDLINK; sqe(&r, IORING_OP_NOP, 0, 0, 0, 0, 2); enter(&r, 2); peek(&r, &c); o = c.res; peek(&r, &c); T("hard link", o == -EBADF && c.res == 0);
	sqe(&r, IORING_OP_NOP, 0, 0, 0, 0, 7)->flags = IOSQE_CQE_SKIP_SUCCESS; sqe(&r, IORING_OP_NOP, 0, 0, 0, 0, 8); c = one(&r); T("no result for success", c.user_data == 8 && !peek(&r, &c));
	struct statx sx; sqe(&r, IORING_OP_STATX, AT_FDCWD, "/tmp/ur", STATX_SIZE, (uintptr_t)&sx, 1); c = one(&r); T("statx", !c.res && sx.stx_size == 11);
	sqe(&r, IORING_OP_FALLOCATE, fd, (void *)100, 0, 0, 1); c = one(&r); struct stat st; fstat(fd, &st); T("fallocate", !c.res && st.st_size == 100); sqe(&r, IORING_OP_FTRUNCATE, fd, 0, 0, 7, 1); c = one(&r); fstat(fd, &st); T("ftruncate", !c.res && st.st_size == 7);
	rmdir("/tmp/urd"); sqe(&r, IORING_OP_MKDIRAT, AT_FDCWD, "/tmp/urd", 0755, 0, 1); c = one(&r); o = !c.res; sqe(&r, IORING_OP_RENAMEAT, AT_FDCWD, "/tmp/ur", AT_FDCWD, (uintptr_t)"/tmp/urd/x", 1); c = one(&r); o += !c.res && !access("/tmp/urd/x", F_OK);
	sqe(&r, IORING_OP_SYMLINKAT, AT_FDCWD, "x", 0, (uintptr_t)"/tmp/urd/y", 1); c = one(&r); o += !c.res && !access("/tmp/urd/y", F_OK); sqe(&r, IORING_OP_LINKAT, AT_FDCWD, "/tmp/urd/x", AT_FDCWD, (uintptr_t)"/tmp/urd/z", 1); c = one(&r); o += !c.res && !access("/tmp/urd/z", F_OK);
	for (const char *q = "xyz"; *q; q++) { char p[20]; sprintf(p, "/tmp/urd/%c", *q); sqe(&r, IORING_OP_UNLINKAT, AT_FDCWD, p, 0, 0, 1); c = one(&r); o += !c.res; } sqe(&r, IORING_OP_UNLINKAT, AT_FDCWD, "/tmp/urd", 0, 0, 1)->unlink_flags = AT_REMOVEDIR; c = one(&r); T("names", o == 7 && !c.res);
	// splice from a pipe to the file
	int p[2]; pipe(p); write(p[1], "spliced", 7); struct io_uring_sqe *q = sqe(&r, IORING_OP_SPLICE, fd, (void *)-1, 7, 3, 1); q->splice_fd_in = p[0]; c = one(&r); pread(fd, b, 10, 0); T("splice", c.res == 7 && !memcmp(b + 3, "spliced", 7));
	sqe(&r, IORING_OP_CLOSE, fd, 0, 0, 0, 1); c = one(&r); T("close", !c.res && fcntl(fd, F_GETFD) < 0); sqe(&r, IORING_OP_CLOSE, r.fd, 0, 0, 0, 1); c = one(&r); T("not the ring itself", c.res == -EBADF);
	// more results than fit
	for (int i = 0; i < 40; i++) { sqe(&r, IORING_OP_NOP, 0, 0, 0, 0, i); enter(&r, 0); } o = 0; int ov = *r.sf & IORING_SQ_CQ_OVERFLOW; for (int i = 0; i < 40; i++) { c = one(&r); o += c.user_data == (unsigned)i; } T("overflow", ov && o == 40 && !(*r.sf & IORING_SQ_CQ_OVERFLOW));
	rm(&r); close(p[0]); close(p[1]);
}

static void waits(void) {
	printf("-- waiting\n"); R r; mk(&r, 16, 0, 0); struct io_uring_cqe c; char b[64] = ""; int p[2]; pipe(p); double t;
	{ struct iovec v = { b, 10 }; sqe(&r, IORING_OP_READV, p[0], &v, 1, 0, 1); enter(&r, 0); v.iov_base = (void *)5; } T("nothing yet", !peek(&r, &c)); after(p[1], "late", 50); c = one(&r); T("a pipe, the vector gone", c.res == 4 && !memcmp(b, "late", 4));
	// a result while the program sleeps in epoll_wait, or in read of an eventfd, or computes
	int ep = epoll_create1(0); struct epoll_event e = { EPOLLIN, { .u32 = 7 } }; epoll_ctl(ep, EPOLL_CTL_ADD, r.fd, &e); sqe(&r, IORING_OP_READ, p[0], b, 10, 0, 2); enter(&r, 0); after(p[1], "epoll", 50); t = now(); int n = epoll_wait(ep, &e, 1, 2000);
	T("epoll", n == 1 && e.data.u32 == 7 && peek(&r, &c) && c.res == 5 && now() - t < 0.5); T("epoll, and empty", epoll_wait(ep, &e, 1, 0) == 0);
	int ev = eventfd(0, 0); T("eventfd", !syscall(427, r.fd, IORING_REGISTER_EVENTFD, &ev, 1)); sqe(&r, IORING_OP_READ, p[0], b, 10, 0, 3); enter(&r, 0); after(p[1], "evfd", 50); uint64_t v; t = now(); read(ev, &v, 8); T("eventfd wakes", v == 1 && peek(&r, &c) && c.res == 4 && now() - t < 0.5); syscall(427, r.fd, IORING_UNREGISTER_EVENTFD, 0, 0);
	sqe(&r, IORING_OP_READ, p[0], b, 10, 0, 4); enter(&r, 0); after(p[1], "spin", 50); t = now(); while (!peek(&r, &c) && now() - t < 2) ; T("no system call at all", c.user_data == 4 && c.res == 4 && now() - t < 0.5);
	int s[2]; socketpair(AF_UNIX, SOCK_STREAM | SOCK_NONBLOCK, 0, s); sqe(&r, IORING_OP_RECV, s[0], b, 10, 0, 5); enter(&r, 0); after(s[1], "nonbl", 30); c = one(&r); T("O_NONBLOCK waits", c.res == 5); sqe(&r, IORING_OP_RECV, s[0], b, 10, 0, 5)->msg_flags = MSG_DONTWAIT; c = one(&r); T("MSG_DONTWAIT does not", c.res == -EAGAIN);
	// times
	struct __kernel_timespec ts = ms(60); sqe(&r, IORING_OP_TIMEOUT, -1, &ts, 1, 0, 6); t = now(); c = one(&r); t = now() - t; T("timeout", c.res == -ETIME && t > 0.055 && t < 0.3);
	ts = ms(5000); sqe(&r, IORING_OP_TIMEOUT, -1, &ts, 1, 2, 7); sqe(&r, IORING_OP_NOP, 0, 0, 0, 0, 1); sqe(&r, IORING_OP_NOP, 0, 0, 0, 0, 2); enter(&r, 3); n = 0; while (peek(&r, &c)) if (c.user_data == 7) n = c.res == 0 ? 1 : 2; T("timeout by count", n == 1);
	sqe(&r, IORING_OP_TIMEOUT, -1, &ts, 1, 0, 8); sqe(&r, IORING_OP_TIMEOUT_REMOVE, -1, (void *)8, 0, 0, 9); enter(&r, 2); n = 0; while (peek(&r, &c)) n += c.user_data == 8 ? c.res == -ECANCELED : c.user_data == 9 && !c.res; T("timeout removed", n == 2);
	ts = ms(40); sqe(&r, IORING_OP_READ, p[0], b, 10, 0, 10)->flags = IOSQE_IO_LINK; sqe(&r, IORING_OP_LINK_TIMEOUT, -1, &ts, 1, 0, 11); t = now(); enter(&r, 2); n = 0; while (peek(&r, &c)) n += c.user_data == 10 ? c.res == -ECANCELED : c.user_data == 11 && c.res == -ETIME; T("limit on a read", n == 2 && now() - t < 0.3);
	after(p[1], "in", 10); ts = ms(400); sqe(&r, IORING_OP_READ, p[0], b, 10, 0, 10)->flags = IOSQE_IO_LINK; sqe(&r, IORING_OP_LINK_TIMEOUT, -1, &ts, 1, 0, 11); enter(&r, 2); n = 0; while (peek(&r, &c)) n += c.user_data == 10 ? c.res == 2 : c.user_data == 11 && c.res == -ECANCELED; T("limit not reached", n == 2);
	ts = ms(20); sqe(&r, IORING_OP_TIMEOUT, -1, &ts, 1, 3, 12)->timeout_flags = IORING_TIMEOUT_MULTISHOT; n = 0; t = now(); for (int i = 0; i < 3; i++) { c = one(&r); n += c.res == -ETIME && !!(c.flags & IORING_CQE_F_MORE) == (i < 2); } T("timeout, three times", n == 3 && now() - t > 0.055);
	struct io_uring_getevents_arg a = { .ts = (uintptr_t)&ts }; t = now(); errno = 0; n = syscall(426, r.fd, 0, 1, IORING_ENTER_GETEVENTS | IORING_ENTER_EXT_ARG, &a, sizeof a); T("wait with a limit", n < 0 && errno == ETIME && now() - t > 0.015);
	sqe(&r, IORING_OP_READ, p[0], b, 10, 0, 13); enter(&r, 0); sqe(&r, IORING_OP_ASYNC_CANCEL, -1, (void *)13, 0, 0, 14); enter(&r, 2); n = 0; while (peek(&r, &c)) n += c.user_data == 13 ? c.res == -ECANCELED : c.user_data == 14 && !c.res; T("cancel", n == 2);
	sqe(&r, IORING_OP_POLL_ADD, p[0], 0, IORING_POLL_ADD_MULTI, 0, 15)->poll32_events = POLLIN; enter(&r, 0); n = 0; for (int i = 0; i < 3; i++) { write(p[1], "x", 1); c = one(&r); n += c.user_data == 15 && c.res & POLLIN && c.flags & IORING_CQE_F_MORE; } T("poll, again and again", n == 3 && !peek(&r, &c));
	sqe(&r, IORING_OP_POLL_REMOVE, -1, (void *)15, 0, 0, 16); enter(&r, 2); n = 0; while (peek(&r, &c)) n += c.user_data == 15 ? c.res == -ECANCELED && !(c.flags & IORING_CQE_F_MORE) : c.user_data == 16 && !c.res; T("poll removed", n == 2); read(p[0], b, 10);
	// all before it first
	sqe(&r, IORING_OP_READ, p[0], b, 10, 0, 17); sqe(&r, IORING_OP_NOP, 0, 0, 0, 0, 18)->flags = IOSQE_IO_DRAIN; sqe(&r, IORING_OP_NOP, 0, 0, 0, 0, 19); enter(&r, 0); n = !peek(&r, &c); after(p[1], "d", 20); enter(&r, 3); for (int i = 17; i < 20; i++) n += peek(&r, &c) && c.user_data == (unsigned)i; T("drain", n == 4);
	close(ep); close(ev); close(p[0]); close(p[1]); close(s[0]); close(s[1]); rm(&r); while (wait(0) > 0) ;
}

static void net(void) {
	printf("-- network\n"); R r; mk(&r, 32, 0, 0); struct io_uring_cqe c; char b[4096]; int n = 0;
	sqe(&r, IORING_OP_SOCKET, AF_INET, 0, 0, SOCK_STREAM, 1); c = one(&r); int l = c.res; struct sockaddr_in in = { .sin_family = AF_INET, .sin_addr.s_addr = htonl(INADDR_LOOPBACK) }; socklen_t al = sizeof in;
	sqe(&r, IORING_OP_BIND, l, &in, 0, sizeof in, 2)->flags = IOSQE_IO_LINK; sqe(&r, IORING_OP_LISTEN, l, 0, 8, 0, 3); enter(&r, 2); n = 0; while (peek(&r, &c)) n += !c.res; T("socket, bind, listen", l >= 0 && n == 2); getsockname(l, (void *)&in, &al);
	sqe(&r, IORING_OP_ACCEPT, l, 0, 0, 0, 4)->ioprio = IORING_ACCEPT_MULTISHOT; enter(&r, 0); int f[3], g[3]; n = 0;
	for (int i = 0; i < 3; i++) { f[i] = socket(AF_INET, SOCK_STREAM | (i == 1 ? SOCK_NONBLOCK : 0), 0); struct sockaddr_in x = in; sqe(&r, IORING_OP_CONNECT, f[i], &x, 0, sizeof x, 5); enter(&r, 2); memset(&x, 0, sizeof x); while (peek(&r, &c)) if (c.user_data == 5) n += !c.res; else if (c.user_data == 4 && c.flags & IORING_CQE_F_MORE) g[i] = c.res; }
	T("connect, one accept for all", n == 3 && g[0] > 0 && g[1] > 0 && g[2] > 0); struct sockaddr_in z = in; z.sin_port = htons(1); int f4 = socket(AF_INET, SOCK_STREAM, 0); sqe(&r, IORING_OP_CONNECT, f4, &z, 0, sizeof z, 6); c = one(&r); T("refused", c.res == -ECONNREFUSED); close(f4);
	sqe(&r, IORING_OP_SEND, f[0], "ping", 4, 0, 7); sqe(&r, IORING_OP_RECV, g[0], b, 100, 0, 8); enter(&r, 2); n = 0; while (peek(&r, &c)) n += c.res == 4; T("send, recv", n == 2 && !memcmp(b, "ping", 4));
	{ struct iovec v[2] = { { "head", 4 }, { "body", 4 } }; struct msghdr m = { .msg_iov = v, .msg_iovlen = 2 }; sqe(&r, IORING_OP_SENDMSG, g[0], &m, 1, 0, 9); enter(&r, 0); } struct iovec v = { b, 100 }; struct msghdr m = { .msg_iov = &v, .msg_iovlen = 1, .msg_flags = 77 }; sqe(&r, IORING_OP_RECVMSG, f[0], &m, 1, 0, 10); enter(&r, 2); n = 0; while (peek(&r, &c)) n += c.res == 8; T("sendmsg, recvmsg", n == 2 && !memcmp(b, "headbody", 8) && m.msg_flags == 0);
	// provided buffers, one recv for all that comes
	static char bufs[8][16]; sqe(&r, IORING_OP_PROVIDE_BUFFERS, 8, bufs, 16, 0, 11)->buf_group = 3; c = one(&r); T("buffers", !c.res);
	struct io_uring_sqe *q = sqe(&r, IORING_OP_RECV, g[1], 0, 0, 0, 12); q->flags = IOSQE_BUFFER_SELECT; q->buf_group = 3; q->ioprio = IORING_RECV_MULTISHOT; enter(&r, 0); n = 0;
	for (int i = 0; i < 3; i++) { char x[8]; sprintf(x, "msg%d", i); send(f[1], x, 4, 0); c = one(&r); unsigned id = c.flags >> 16; n += c.user_data == 12 && c.res == 4 && c.flags & IORING_CQE_F_MORE && c.flags & IORING_CQE_F_BUFFER && id == (unsigned)i && !memcmp(bufs[id], x, 4); }
	T("one recv, many messages", n == 3); shutdown(f[1], SHUT_WR); c = one(&r); T("its end", c.user_data == 12 && c.res == 0 && !(c.flags & IORING_CQE_F_MORE));
	struct io_uring_buf_ring *br = mmap(0, 4096, 3, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0); struct io_uring_buf_reg rg = { .ring_addr = (uintptr_t)br, .ring_entries = 4, .bgid = 5 }; T("ring of buffers", !syscall(427, r.fd, IORING_REGISTER_PBUF_RING, &rg, 1));
	for (int i = 0; i < 2; i++) { br->bufs[i].addr = (uintptr_t)bufs[i]; br->bufs[i].len = 16; br->bufs[i].bid = 40 + i; } __atomic_store_n(&br->tail, 2, __ATOMIC_RELEASE); send(f[2], "0123456789abcdefABCDEF", 22, 0); n = 0;
	for (int i = 0; i < 3; i++) { q = sqe(&r, IORING_OP_RECV, g[2], 0, 0, 0, 13); q->flags = IOSQE_BUFFER_SELECT; q->buf_group = 5; c = one(&r); if (i < 2) n += c.res == (i ? 6 : 16) && c.flags >> 16 == 40u + i; else n += c.res == -ENOBUFS; } T("taken in turn, and none left", n == 3 && !memcmp(bufs[1], "ABCDEF", 6));
	sqe(&r, IORING_OP_SEND_ZC, f[2], "zc", 2, 0, 14); enter(&r, 2); peek(&r, &c); n = c.res == 2 && c.flags & IORING_CQE_F_MORE; peek(&r, &c); T("send without a copy", n && c.flags & IORING_CQE_F_NOTIF);
	// a send that has to wait for the reader
	int s[2]; socketpair(AF_UNIX, SOCK_STREAM, 0, s); size_t big = 4 << 20; char *x = malloc(big), *y = malloc(big); for (size_t i = 0; i < big; i++) x[i] = i * 31 >> 3; size_t in1 = 0, out = 0; int pi = 0, po = 0, w = 0;
	while (in1 < big && w++ < 100000) { if (!po && out < big) { sqe(&r, IORING_OP_SEND, s[0], x + out, big - out, 0, 20); po = 1; } if (!pi) { sqe(&r, IORING_OP_RECV, s[1], y + in1, big - in1, 0, 21); pi = 1; } c = one(&r); if (c.res <= 0) break; if (c.user_data == 20) { out += c.res; po = 0; } else { in1 += c.res; pi = 0; } } T("4 MB each way through the ring", in1 == big && !memcmp(x, y, big));
	sqe(&r, IORING_OP_ASYNC_CANCEL, l, 0, 0, 0, 22)->cancel_flags = IORING_ASYNC_CANCEL_FD | IORING_ASYNC_CANCEL_ALL; enter(&r, 2); n = 0; while (peek(&r, &c)) n += c.user_data == 4 ? c.res == -ECANCELED : c.user_data == 22 && c.res == 1; T("cancel by file", n == 2);
	free(x); free(y); for (int i = 0; i < 3; i++) { close(f[i]); close(g[i]); } close(l); close(s[0]); close(s[1]); rm(&r);
}

static R shared; static int pp[2];
static void *leaver(void *a) { sqe(&shared, IORING_OP_READ, pp[0], a, 4, 0, 1); enter(&shared, 0); usleep(30000); return 0; }
static void *waiter(void *a) { struct io_uring_cqe c = one(&shared); *(int *)a = c.res; return 0; }
static void onsig(int s) { (void)s; }
static void rest(void) {
	printf("-- registered things, threads, modes\n"); R r; mk(&r, 8, 0, 0); struct io_uring_cqe c; static char buf[8192]; char b[64]; int n;
	struct { struct io_uring_probe p; struct io_uring_probe_op o[64]; } pr; memset(&pr, 0, sizeof pr); T("probe", !syscall(427, r.fd, IORING_REGISTER_PROBE, &pr, 64) && pr.p.last_op >= IORING_OP_SEND_ZC && pr.o[IORING_OP_READ].flags & 1 && !(pr.o[IORING_OP_FUTEX_WAIT].flags & 1));
	int fds[4] = { -1, -1, -1, -1 }; T("files", !syscall(427, r.fd, IORING_REGISTER_FILES, fds, 4)); struct io_uring_sqe *q = sqe(&r, IORING_OP_OPENAT, AT_FDCWD, "/tmp/ur2", 0644, 0, 1); q->open_flags = O_CREAT | O_RDWR | O_TRUNC; q->file_index = 3; c = one(&r); T("open into them", !c.res);
	struct iovec v = { buf, 8192 }; T("memory", !syscall(427, r.fd, IORING_REGISTER_BUFFERS, &v, 1)); strcpy(buf, "fixed"); sqe(&r, IORING_OP_WRITE_FIXED, 2, buf, 5, 0, 2)->flags = IOSQE_FIXED_FILE | IOSQE_IO_LINK; sqe(&r, IORING_OP_READ_FIXED, 2, buf + 100, 5, 0, 3)->flags = IOSQE_FIXED_FILE; enter(&r, 2); n = 0; while (peek(&r, &c)) n += c.res == 5; T("both used", n == 2 && !memcmp(buf + 100, "fixed", 5));
	sqe(&r, IORING_OP_READ_FIXED, 2, b, 5, 0, 3)->flags = IOSQE_FIXED_FILE; c = one(&r); T("other memory refused", c.res == -EFAULT); sqe(&r, IORING_OP_FIXED_FD_INSTALL, 2, 0, 0, 0, 4)->flags = IOSQE_FIXED_FILE; c = one(&r); n = c.res; T("a descriptor of it", n >= 0 && pread(n, b, 5, 0) == 5 && !memcmp(b, "fixed", 5)); close(n);
	q = sqe(&r, IORING_OP_CLOSE, 0, 0, 0, 0, 5); q->file_index = 3; c = one(&r); n = !c.res; sqe(&r, IORING_OP_READ, 2, b, 5, 0, 3)->flags = IOSQE_FIXED_FILE; c = one(&r); T("closed there", n && c.res == -EBADF);
	struct io_uring_rsrc_update up = { .offset = -1u, .data = r.fd }; T("registered ring", syscall(427, r.fd, IORING_REGISTER_RING_FDS, &up, 1) == 1 && up.offset < 16); sqe(&r, IORING_OP_NOP, 0, 0, 0, 0, 6); atomic_store(r.st, r.tail); T("entered by its number", syscall(426, up.offset, 1, 1, IORING_ENTER_GETEVENTS | IORING_ENTER_REGISTERED_RING, 0, 0) == 1 && peek(&r, &c) && c.user_data == 6);
	R o; mk(&o, 4, 0, 0); q = sqe(&r, IORING_OP_MSG_RING, o.fd, 0, 55, 77, 7); c = one(&r); struct io_uring_cqe d = one(&o); T("a message to another ring", !c.res && d.res == 55 && d.user_data == 77); rm(&o);
	mk(&o, 4, IORING_SETUP_SQPOLL, 0); sqe(&o, IORING_OP_NOP, 0, 0, 0, 0, 1); atomic_store(o.st, o.tail); T("SQPOLL asks to be woken", *o.sf & IORING_SQ_NEED_WAKEUP && syscall(426, o.fd, 1, 1, IORING_ENTER_SQ_WAKEUP | IORING_ENTER_GETEVENTS, 0, 0) == 1 && peek(&o, &c)); rm(&o);
	mk(&o, 4, IORING_SETUP_R_DISABLED | IORING_SETUP_SINGLE_ISSUER | IORING_SETUP_DEFER_TASKRUN, 0); sqe(&o, IORING_OP_NOP, 0, 0, 0, 0, 1); errno = 0; n = enter(&o, 1) < 0 && errno == EBADFD; n += !syscall(427, o.fd, IORING_REGISTER_ENABLE_RINGS, 0, 0); atomic_store(o.st, o.tail); n += syscall(426, o.fd, 1, 1, 1, 0, 0) == 1; T("off until enabled", n == 3); rm(&o);
	// the task that submitted ends: what it waits for is cancelled
	pipe(pp); mk(&shared, 4, 0, 0); pthread_t a, w; int res = 1; pthread_create(&a, 0, leaver, b); pthread_join(a, 0); write(pp[1], "gone", 4); pthread_create(&w, 0, waiter, &res); pthread_join(w, 0); T("its thread ended", res == -ECANCELED && read(pp[0], b, 4) == 4);
	// a thread waits, the one that submitted sleeps elsewhere
	sqe(&shared, IORING_OP_READ, pp[0], b, 4, 0, 2); enter(&shared, 0); res = 1; pthread_create(&w, 0, waiter, &res); after(pp[1], "thrd", 40); pthread_join(w, 0); T("another thread waits", res == 4);
	struct sigaction sa = { .sa_handler = onsig }; sigaction(SIGALRM, &sa, 0); alarm(1); errno = 0; n = enter(&shared, 1); T("a signal ends the wait", n < 0 && errno == EINTR);
	sqe(&shared, IORING_OP_READ, pp[0], b, 4, 0, 3); pid_t p = fork(); if (!p) { enter(&shared, 1); _exit(0); } usleep(30000); kill(p, 9); waitpid(p, 0, 0); rm(&shared); T("killed while waiting", 1);
	for (int i = 0; i < 200; i++) { R x; if (mk(&x, 64, 0, 0)) { bad++; break; } sqe(&x, IORING_OP_READ, pp[0], b, 4, 0, 1); enter(&x, 0); rm(&x); } T("200 rings", 1); rm(&r);
	// long chains, and entries that cancel each other in turn
	mk(&r, 2048, 0, 0); for (int i = 0; i < 2000; i++) sqe(&r, IORING_OP_NOP, 0, 0, 0, 0, i)->flags = i < 1999 ? IOSQE_IO_LINK : 0; enter(&r, 2000); int m = 0; while (peek(&r, &c)) m += c.user_data == (unsigned)m && !c.res; T("a chain of 2000", m == 2000);
	for (int i = 0; i < 1000; i++) { sqe(&r, IORING_OP_READ, pp[0], b, 4, 0, i)->flags = IOSQE_IO_HARDLINK; sqe(&r, IORING_OP_ASYNC_CANCEL, -1, (void *)(uintptr_t)(i + 1), 0, 0, 5000); } enter(&r, 0); sqe(&r, IORING_OP_ASYNC_CANCEL, -1, (void *)0, 0, 0, 5000); enter(&r, 2001); m = 0; while (peek(&r, &c)) m += c.user_data < 1000 && c.res == -ECANCELED; T("1000 that cancel the next", m == 1000); rm(&r);
	mk(&r, 128, 0, 0); double t = now(); int k = 0; for (int i = 0; i < 2000; i++) { for (int j = 0; j < 100; j++) sqe(&r, IORING_OP_NOP, 0, 0, 0, 0, j); enter(&r, 100); while (peek(&r, &c)) k++; } t = now() - t; printf("nop: %d in %.0f ms, %.0f ns each\n", k, t * 1e3, t / k * 1e9); rm(&r); unlink("/tmp/ur2");
}
int main(void) { setvbuf(stdout, 0, _IOLBF, 0); files(); waits(); net(); rest(); printf(bad ? "%d BAD\n" : "all ok\n", bad); return bad != 0; }
