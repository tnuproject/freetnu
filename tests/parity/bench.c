/* What a kernel does for a program, timed. Prints "@B name value unit". Each part takes about half a second. */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <linux/futex.h>
#include <poll.h>
#include <pthread.h>
#include <sched.h>
#include <signal.h>
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/epoll.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/un.h>
#include <sys/wait.h>
#include <netinet/in.h>
#include <netinet/tcp.h>
#include <time.h>
#include <unistd.h>
#define SPAN 0.4
static char dir[200];
static double now(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec + t.tv_nsec / 1e9; }
static void say(const char *n, double v, const char *u) { printf("@B %s %.2f %s\n", n, v, u); fflush(stdout); }
/* one operation, in ns: the best of three spans */
#define NS(name, op) do { double best = 1e18; for (int r_ = 0; r_ < 3; r_++) { long n = 0; double t0_ = now(), t1_; do { for (int i_ = 0; i_ < 64; i_++) { op; n++; } t1_ = now(); } while (t1_ - t0_ < SPAN / 3); double v_ = (t1_ - t0_) / n * 1e9; if (v_ < best) best = v_; } say(name, best, "ns"); } while (0)

/* so many processes do the same for a while; how often altogether */
static double many(int procs, void (*op)(int, int)) {
	atomic_long *sum = mmap(0, 4096, PROT_READ | PROT_WRITE, MAP_SHARED | MAP_ANONYMOUS, -1, 0); double a = now();
	for (int p = 0; p < procs; p++) if (!fork()) { long n = 0; while (now() - a < SPAN) { for (int i = 0; i < 32; i++) op(p, i); n += 32; } atomic_fetch_add(sum, n); _exit(0); }
	while (wait(0) > 0); double b = now(); long v = atomic_load(sum); munmap(sum, 4096); return v / (b - a);
}
static void op_getppid(int p, int i) { syscall(SYS_getppid); }
static void op_stat(int p, int i) { struct stat s; stat("/usr/bin/gcc", &s); }
static void op_openclose(int p, int i) { close(open("/usr/bin/gcc", O_RDONLY)); }
static void op_pread(int p, int i) { static int fd = -1; static char b[4096]; if (fd < 0) fd = open("/usr/bin/python3", O_RDONLY); pread(fd, b, 4096, 4096 * (i * 7)); }
static void op_fault(int p, int i) { char *m = mmap(0, 65536, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0); for (int k = 0; k < 16; k++) m[k * 4096] = 1; munmap(m, 65536); }
static void op_pipe(int p, int i) { static int f[2]; static char b[512]; if (!f[1]) pipe(f); write(f[1], b, 512); read(f[0], b, 512); }
static void op_create(int p, int i) { char n[260]; snprintf(n, sizeof n, "%s/c%d.%d", dir, p, i); close(open(n, O_CREAT | O_WRONLY, 0644)); unlink(n); }
static void op_fork(int p, int i) { if (!vfork()) _exit(0); wait(0); }
static void scale(const char *n, void (*op)(int, int)) {
	int c = sysconf(_SC_NPROCESSORS_ONLN); char s[80]; double one = many(1, op), all = many(c, op);
	snprintf(s, sizeof s, "%s-1p", n); say(s, one / 1000, "k/s"); snprintf(s, sizeof s, "%s-%dp", n, c); say(s, all / 1000, "k/s");
}
static void pingpong(const char *n, int a[2], int b[2]) {
	char c = 0; pid_t p = fork(); if (!p) { while (read(a[0], &c, 1) == 1 && c != 'q') write(b[1], &c, 1); _exit(0); }
	NS(n, { write(a[1], &c, 1); read(b[0], &c, 1); }); c = 'q'; write(a[1], &c, 1); waitpid(p, 0, 0);
}
static void stream(const char *n, int w, int r) {
	static char b[65536]; pid_t p = fork(); if (!p) { for (;;) if (write(w, b, sizeof b) <= 0) _exit(0); }
	double a = now(), e; long t = 0; do { ssize_t k = read(r, b, sizeof b); if (k > 0) t += k; e = now(); } while (e - a < SPAN); kill(p, 9); waitpid(p, 0, 0); say(n, t / (e - a) / 1e6, "MB/s");
}
static atomic_int turn; static atomic_int stop;
static int fut(atomic_int *u, int op, int v) { return syscall(SYS_futex, u, op | FUTEX_PRIVATE_FLAG, v, 0, 0, 0); }
static void *futpong(void *x) { while (!stop) { while (turn != 1 && !stop) fut(&turn, FUTEX_WAIT, 0); turn = 0; fut(&turn, FUTEX_WAKE, 1); } return 0; }
static pthread_mutex_t mu = PTHREAD_MUTEX_INITIALIZER; static long held;
static void *locker(void *x) { double a = now(); long n = 0; while (now() - a < SPAN) for (int i = 0; i < 64; i++) { pthread_mutex_lock(&mu); held++; pthread_mutex_unlock(&mu); n++; } return (void *)n; }
static void *nothing(void *x) { return 0; }
static int tcp(int s[2]) {
	int l = socket(AF_INET, SOCK_STREAM, 0), one = 1; struct sockaddr_in a = { .sin_family = AF_INET, .sin_addr.s_addr = htonl(INADDR_LOOPBACK) }; socklen_t n = sizeof a;
	if (bind(l, (void *)&a, n) || listen(l, 1) || getsockname(l, (void *)&a, &n)) return -1; s[0] = socket(AF_INET, SOCK_STREAM, 0); if (connect(s[0], (void *)&a, n)) return -1; s[1] = accept(l, 0, 0);
	setsockopt(s[0], IPPROTO_TCP, TCP_NODELAY, &one, 4); setsockopt(s[1], IPPROTO_TCP, TCP_NODELAY, &one, 4); close(l); return 0;
}
int main(int argc, char **argv) {
	char c = 0, n[260]; int a[2], b[2]; signal(SIGPIPE, SIG_IGN); snprintf(dir, sizeof dir, "%s", argc > 1 ? argv[1] : "/tmp");
	NS("syscall", syscall(SYS_getppid));
	int z = open("/dev/zero", O_RDONLY), nl = open("/dev/null", O_WRONLY); static char big[1 << 20];
	NS("read-1-byte", read(z, &c, 1)); NS("write-1-byte", write(nl, &c, 1));
	struct stat st; NS("stat", stat("/usr/bin/gcc", &st)); NS("open-close", close(open("/usr/bin/gcc", O_RDONLY)));
	NS("clock_gettime-syscall", syscall(SYS_clock_gettime, 1, &(struct timespec){0}));
	NS("signal", raise(SIGWINCH));
	pipe(a); pipe(b); pingpong("switch-pipe", a, b);
	socketpair(AF_UNIX, SOCK_STREAM, 0, a); socketpair(AF_UNIX, SOCK_STREAM, 0, b); pingpong("switch-unix-socket", a, b);
	if (!tcp(a) && !tcp(b)) { int x[2] = { a[1], a[0] }, y[2] = { b[1], b[0] }; pingpong("switch-tcp", x, y); }
	pthread_t t; pthread_create(&t, 0, futpong, 0); NS("switch-futex", { turn = 1; fut(&turn, FUTEX_WAKE, 1); while (turn != 0) fut(&turn, FUTEX_WAIT, 1); }); stop = 1; turn = 1; fut(&turn, FUTEX_WAKE, 9); pthread_join(t, 0);
	int e = epoll_create1(0); pipe(a); struct epoll_event ev = { .events = EPOLLIN }; epoll_ctl(e, EPOLL_CTL_ADD, a[0], &ev); write(a[1], &c, 1); NS("epoll_wait", epoll_wait(e, &ev, 1, 0));
	for (int i = 0; i < 200; i++) { int q[2]; pipe(q); epoll_ctl(e, EPOLL_CTL_ADD, q[0], &ev); } NS("epoll_wait-200-idle", epoll_wait(e, &ev, 1, 0));
	NS("fork-exit", { pid_t p = fork(); if (!p) _exit(0); waitpid(p, 0, 0); });
	NS("fork-exec", { pid_t p = vfork(); if (!p) { execl("/bin/true", "true", (char *)0); _exit(1); } waitpid(p, 0, 0); });
	NS("thread", { pthread_t q; pthread_create(&q, 0, nothing, 0); pthread_join(q, 0); });
	NS("mmap-touch-1MB", { char *m = mmap(0, 1 << 20, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0); for (int k = 0; k < 256; k++) m[k * 4096] = 1; munmap(m, 1 << 20); });
	{ size_t L = 256 << 20; double t0 = now(); char *m = mmap(0, L, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0); for (size_t k = 0; k < L; k += 4096) m[k] = 1; say("first-touch", L / (now() - t0) / 1e6, "MB/s"); munmap(m, L); }
	pipe(a); stream("pipe", a[1], a[0]); socketpair(AF_UNIX, SOCK_STREAM, 0, a); stream("unix-socket", a[1], a[0]); if (!tcp(a)) stream("tcp-loopback", a[0], a[1]);
	{ int N = 4; pthread_t q[8]; long s = 0; double t0 = now(); for (int i = 0; i < N; i++) pthread_create(&q[i], 0, locker, 0); for (int i = 0; i < N; i++) { void *v; pthread_join(q[i], &v); s += (long)v; } say("mutex-4-threads", s / (now() - t0) / 1e6, "M/s"); }
	scale("syscalls", op_getppid); scale("stats", op_stat); scale("opens", op_openclose); scale("preads", op_pread); scale("faults-64K", op_fault); scale("pipes", op_pipe); scale("creates", op_create); scale("vforks", op_fork);
	snprintf(n, sizeof n, "%s/big", dir); int f = open(n, O_CREAT | O_RDWR | O_TRUNC, 0644); double t0 = now(); for (int i = 0; i < 256; i++) write(f, big, sizeof big); double t1 = now(); fdatasync(f); say("write-256MB-cached", 256 / (t1 - t0) * 1.048576, "MB/s"); say("write-256MB-to-disk", 256 / (now() - t0) * 1.048576, "MB/s");
	t0 = now(); lseek(f, 0, 0); while (read(f, big, sizeof big) > 0); say("read-256MB-cached", 256 / (now() - t0) * 1.048576, "MB/s");
	fsync(f); posix_fadvise(f, 0, 0, POSIX_FADV_DONTNEED); int d = open(n, O_RDONLY | O_DIRECT); if (d >= 0) { void *p; posix_memalign(&p, 4096, 1 << 20); t0 = now(); long s = 0; ssize_t k; while ((k = read(d, p, 1 << 20)) > 0) s += k; say("read-direct-1MB", s / (now() - t0) / 1e6, "MB/s"); unsigned sd = 7; NS("read-direct-4K", pread(d, p, 4096, (long)(rand_r(&sd) % 65536) * 4096)); }
	NS("write-4K-fdatasync", { pwrite(f, big, 4096, 0); fdatasync(f); }); unlink(n); return 0;
}
