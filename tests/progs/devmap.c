/* Device memory in programs, without a GPU: /dev/gfxtest (boot option
 * `gfxtest`) hands out buffers the way a graphics driver does. Checks demand
 * paging through the device's pager, revoking and moving a mapped buffer,
 * fork, partial unmap, protection changes, write-combining pages, the
 * buffer's descriptor (size, passing over a socket) and fences in poll and
 * epoll. See docs/design/graphics.md, sections 4 and 5.
 *
 * Exit status 0 and "devmap: all N checks passed" when everything holds. */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <setjmp.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/epoll.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#define GT_CREATE 0x4701
#define GT_FENCE  0x4702
#define GT_FRAMES 0x4703
#define GB_MOVE   0x4710
#define GB_REVOKE 0x4711
#define GB_STAT   0x4712
#define GB_PTE    0x4713
#define GB_KFILL  0x4714
#define F_WC 1
#define F_RO_FIRST 2

#define PG 4096
static int checks, failed, dev;

static void check(int ok, const char *what)
{
	checks++;
	if (!ok) { failed++; printf("FAIL: %s (errno %d)\n", what, errno); }
}

struct stat2 { uint64_t faults, mappings; };
static struct stat2 bstat(int fd) { struct stat2 s = {0, 0}; ioctl(fd, GB_STAT, &s); return s; }
static int create(unsigned pages, unsigned flags) { unsigned a[2] = { pages, flags }; return ioctl(dev, GT_CREATE, a); }
static uint64_t pte(int fd, void *p) { uint64_t v = (uint64_t)(uintptr_t)p; ioctl(fd, GB_PTE, &v); return v; }

static sigjmp_buf jb;
static void on_segv(int s) { siglongjmp(jb, s); }
/* 0 if the access went through, else the signal */
static int try_write(volatile char *p, char v) { int s = sigsetjmp(jb, 1); if (s) return s; *p = v; return 0; }
static int try_read(volatile char *p) { int s = sigsetjmp(jb, 1); if (s) return s; (void)*p; return 0; }

static long ms_now(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec * 1000 + t.tv_nsec / 1000000; }

int main(void)
{
	signal(SIGSEGV, on_segv);
	signal(SIGBUS, on_segv);
	dev = open("/dev/gfxtest", O_RDWR);
	if (dev < 0) { printf("devmap: /dev/gfxtest: %s (boot with gfxtest)\n", strerror(errno)); return 2; }
	long frames0 = ioctl(dev, GT_FRAMES);

	/* 1: demand paging, one fault per page touched */
	int b = create(16, 0);
	check(b >= 0, "create buffer");
	char *m = mmap(NULL, 16 * PG, PROT_READ | PROT_WRITE, MAP_SHARED, b, 0);
	check(m != MAP_FAILED, "mmap buffer");
	check(bstat(b).faults == 0 && bstat(b).mappings == 0, "nothing entered before the first touch");
	for (int i = 0; i < 16; i++) m[i * PG + 7] = 'a' + i;
	check(bstat(b).faults == 16 && bstat(b).mappings == 16, "one fault per page");
	for (int i = 0; i < 16; i++) m[i * PG + 9] = 1;
	check(bstat(b).faults == 16, "no fault for pages already there");
	check(mmap(NULL, PG, PROT_READ, MAP_PRIVATE, b, 0) == MAP_FAILED, "private mapping refused");

	/* 2: a second mapping shows the same memory */
	char *m2 = mmap(NULL, 16 * PG, PROT_READ | PROT_WRITE, MAP_SHARED, b, 0);
	check(m2 != MAP_FAILED && m2[3 * PG + 7] == 'd', "second mapping sees the data");
	m2[5 * PG] = 'X';
	check(m[5 * PG] == 'X', "writes are shared between mappings");
	check(bstat(b).mappings == 18, "frames listed once per place they are entered");

	/* 3: the device moves the buffer while it is mapped */
	uint64_t before = pte(b, m) & 0x000ffffffffff000ull;
	long r = ioctl(b, GB_MOVE);
	check(r == 18, "move revoked every mapping");
	check(bstat(b).mappings == 0, "nothing entered after the move");
	int same = 1;
	for (int i = 0; i < 16; i++) same &= m[i * PG + 7] == 'a' + i;
	check(same && m2[5 * PG] == 'X', "data followed the buffer to its new frames");
	check((pte(b, m) & 0x000ffffffffff000ull) != before, "the page is a different frame now");
	m[2 * PG + 100] = 'm';
	check(m2[2 * PG + 100] == 'm', "both mappings follow the move");

	/* 4: the kernel reads user memory that was revoked (write(2) from the mapping) */
	int p[2]; char back[8] = "";
	check(pipe(p) == 0, "pipe");
	ioctl(b, GB_REVOKE);
	check(write(p[1], m + 7 * PG + 7, 1) == 1 && read(p[0], back, 1) == 1 && back[0] == 'h', "system call faults the page in again");
	ioctl(b, GB_REVOKE);
	check(write(p[1], "Q", 1) == 1 && read(p[0], m + 8 * PG, 1) == 1 && m2[8 * PG] == 'Q', "system call writes into a revoked page");

	/* 5: fork: the child asks the pager itself and shares the memory */
	ioctl(b, GB_KFILL, 'k');
	uint64_t maps = bstat(b).mappings;
	pid_t c = fork();
	if (c == 0) {
		int ok = m[0] == 'k' && m[15 * PG + 4095] == 'k';
		m[4 * PG] = 'C';
		_exit(ok ? 0 : 1);
	}
	int st = -1; waitpid(c, &st, 0);
	check(WIFEXITED(st) && WEXITSTATUS(st) == 0, "child reads the buffer");
	check(bstat(b).mappings == maps, "the child's entries left the frame lists when it exited");
	check(m[4 * PG] == 'C', "parent sees the child's write");

	/* 6: unmapping the middle keeps both ends at their offsets */
	for (int i = 0; i < 16; i++) m[i * PG] = 'A' + i;
	check(munmap(m2 + 4 * PG, 8 * PG) == 0, "munmap the middle");
	check(m2[3 * PG] == 'D' && m2[12 * PG] == 'M' && m2[15 * PG] == 'P', "the ends still show their pages");
	check(try_read(m2 + 6 * PG) != 0, "the hole faults");
	ioctl(b, GB_REVOKE);
	check(m2[12 * PG] == 'M' && m2[1 * PG] == 'B', "offsets survive a revoke after the split");
	munmap(m2, 4 * PG); munmap(m2 + 12 * PG, 4 * PG);

	/* 7: protection */
	check(mprotect(m, 16 * PG, PROT_READ) == 0, "mprotect read-only");
	check(m[PG] == 'B' && try_write(m + PG, 'z') == SIGSEGV && m[PG] == 'B', "write to a read-only mapping is refused");
	check(mprotect(m, 16 * PG, PROT_READ | PROT_WRITE) == 0 && try_write(m + PG, 'z') == 0 && m[PG] == 'z', "writable again");
	int b2 = create(4, F_RO_FIRST);
	char *q = mmap(NULL, 4 * PG, PROT_READ | PROT_WRITE, MAP_SHARED, b2, 0);
	check(q != MAP_FAILED && q[0] == 0 && !(pte(b2, q) & 2), "the pager can enter a page read-only");
	uint64_t f1 = bstat(b2).faults;
	q[0] = 5;
	check(q[0] == 5 && (pte(b2, q) & 2) && bstat(b2).faults == f1 + 1, "the write went back to the pager");

	/* 8: beyond the end of the object */
	char *big = mmap(NULL, 8 * PG, PROT_READ | PROT_WRITE, MAP_SHARED, b2, 0);
	check(big != MAP_FAILED && try_write(big + 3 * PG, 1) == 0, "last page of the object");
	check(try_write(big + 4 * PG, 1) != 0, "access past the object faults");
	munmap(big, 8 * PG); munmap(q, 4 * PG);

	/* 9: write-combining pages */
	int w = create(4, F_WC);
	char *wm = mmap(NULL, 4 * PG, PROT_READ | PROT_WRITE, MAP_SHARED, w, 0);
	memset(wm, 0x5a, 4 * PG);
	uint64_t cache = 0x98; /* PWT | PCD | PAT */
	m[0] = 'A';
	check((pte(w, wm) & cache) != 0 && (pte(b, m) & cache) == 0, "write-combining entry differs from ordinary memory");
	check((pte(w, wm) & (1ull << 53)) && (pte(w, wm) & (1ull << 9)), "device pages are marked as the device's");
	int allz = 1; for (int i = 0; i < 4 * PG; i++) allz &= wm[i] == 0x5a;
	check(allz, "write-combined memory reads back");
	munmap(wm, 4 * PG); close(w);

	/* 10: the descriptor */
	struct stat sb;
	check(lseek(b, 0, SEEK_END) == 16 * PG && fstat(b, &sb) == 0 && sb.st_size == 16 * PG, "size through lseek and fstat");
	char link[64] = ""; char path[32];
	snprintf(path, sizeof path, "/proc/self/fd/%d", b);
	check(readlink(path, link, sizeof link - 1) > 0 && strcmp(link, "anon_inode:gfxtest-buf") == 0, "name in /proc/self/fd");
	int sv[2];
	check(socketpair(AF_UNIX, SOCK_STREAM, 0, sv) == 0, "socketpair");
	m[10 * PG] = 'S';
	c = fork();
	if (c == 0) {
		close(b); munmap(m, 16 * PG);
		char cb[CMSG_SPACE(sizeof(int))]; char d;
		struct iovec io = { &d, 1 };
		struct msghdr mh = { .msg_iov = &io, .msg_iovlen = 1, .msg_control = cb, .msg_controllen = sizeof cb };
		if (recvmsg(sv[0], &mh, 0) != 1) _exit(10);
		struct cmsghdr *cm = CMSG_FIRSTHDR(&mh);
		if (!cm || cm->cmsg_type != SCM_RIGHTS) _exit(11);
		int fd; memcpy(&fd, CMSG_DATA(cm), sizeof fd);
		char *x = mmap(NULL, 16 * PG, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
		if (x == MAP_FAILED) _exit(12);
		if (x[10 * PG] != 'S') _exit(13);
		x[11 * PG] = 'R';
		_exit(0);
	}
	{
		char cb[CMSG_SPACE(sizeof(int))] = {0}; char d = 'f';
		struct iovec io = { &d, 1 };
		struct msghdr mh = { .msg_iov = &io, .msg_iovlen = 1, .msg_control = cb, .msg_controllen = sizeof cb };
		struct cmsghdr *cm = CMSG_FIRSTHDR(&mh);
		cm->cmsg_level = SOL_SOCKET; cm->cmsg_type = SCM_RIGHTS; cm->cmsg_len = CMSG_LEN(sizeof(int));
		memcpy(CMSG_DATA(cm), &b, sizeof b);
		check(sendmsg(sv[1], &mh, 0) == 1, "send the buffer over a socket");
	}
	st = -1; waitpid(c, &st, 0);
	check(WIFEXITED(st) && WEXITSTATUS(st) == 0, "another process maps the received buffer");
	if (WIFEXITED(st) && WEXITSTATUS(st)) printf("  child status %d\n", WEXITSTATUS(st));
	check(m[11 * PG] == 'R', "and its write arrives here");

	/* 11: the mapping keeps the buffer alive after close */
	close(b);
	check(m[10 * PG] == 'S' && try_write(m + 14 * PG, 'L') == 0, "mapping outlives the descriptor");
	munmap(m, 16 * PG);
	close(b2);
	check(ioctl(dev, GT_FRAMES) == frames0, "no frame is left entered anywhere");

	/* 12: fences */
	int f = ioctl(dev, GT_FENCE, 300);
	struct pollfd pf = { f, POLLIN, 0 };
	check(f >= 0 && poll(&pf, 1, 0) == 0, "a fence is not ready at once");
	long t0 = ms_now();
	check(poll(&pf, 1, 5000) == 1 && (pf.revents & POLLIN), "poll wakes when the fence signals");
	long dt = ms_now() - t0;
	check(dt >= 200 && dt < 3000, "and not before or long after");
	int f2 = ioctl(dev, GT_FENCE, 200);
	int ep = epoll_create1(0);
	struct epoll_event ev = { .events = EPOLLIN, .data.fd = f2 }, got;
	check(epoll_ctl(ep, EPOLL_CTL_ADD, f2, &ev) == 0 && epoll_wait(ep, &got, 1, 0) == 0, "epoll: not ready");
	check(epoll_wait(ep, &got, 1, 5000) == 1 && got.data.fd == f2, "epoll: ready");
	char one;
	check(read(f2, &one, 1) == -1 && errno == EINVAL, "a fence has nothing to read");

	if (failed) { printf("devmap: %d of %d checks FAILED\n", failed, checks); return 1; }
	printf("devmap: all %d checks passed\n", checks);
	return 0;
}
