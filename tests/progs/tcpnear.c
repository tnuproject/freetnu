// TCP between two sockets of this machine: every byte arrives, in order, however it is written and read, and also when somebody begins to look at the packets meanwhile.
#define _GNU_SOURCE
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <linux/if_ether.h>
#include <linux/if_packet.h>
#include <netinet/tcp.h>
#include <poll.h>
#include <pthread.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/epoll.h>
#include <sys/ioctl.h>
#include <sys/sendfile.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <sys/uio.h>
#include <time.h>
#include <unistd.h>
static int bad;
#define OK(what, c) do { int ok_ = !!(c); if (!ok_) bad++; printf("%s %s (errno %d)\n", ok_ ? "ok   " : "WRONG", what, ok_ ? 0 : errno); fflush(stdout); } while (0)
static double now(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec + t.tv_nsec / 1e9; }
static int pairs(int s[2], int six, int rcv) {
	int l = socket(six ? AF_INET6 : AF_INET, SOCK_STREAM, 0); struct sockaddr_storage a = {0}; socklen_t n = sizeof a;
	if (six) { struct sockaddr_in6 *x = (void *)&a; x->sin6_family = AF_INET6; x->sin6_addr = in6addr_loopback; } else { struct sockaddr_in *x = (void *)&a; x->sin_family = AF_INET; x->sin_addr.s_addr = htonl(INADDR_LOOPBACK); }
	if (rcv) setsockopt(l, SOL_SOCKET, SO_RCVBUF, &rcv, 4);
	if (bind(l, (void *)&a, six ? sizeof(struct sockaddr_in6) : sizeof(struct sockaddr_in)) || listen(l, 4) || getsockname(l, (void *)&a, &n)) return -1;
	s[0] = socket(six ? AF_INET6 : AF_INET, SOCK_STREAM, 0); if (rcv) setsockopt(s[0], SOL_SOCKET, SO_SNDBUF, &rcv, 4);
	if (connect(s[0], (void *)&a, n)) return -1;
	s[1] = accept(l, 0, 0); close(l); return s[1] < 0 ? -1 : 0;
}
struct job { int fd; long total; unsigned seed; int how; long done, wrong; };
static unsigned char at(long i) { return (unsigned char)(i * 2654435761u >> 13 ^ i); }
static void *writer(void *p) {
	struct job *j = p; static __thread unsigned char b[300000]; unsigned r = j->seed;
	while (j->done < j->total) {
		long k = rand_r(&r) % (j->how & 1 ? 300 : sizeof b) + 1; if (k > j->total - j->done) k = j->total - j->done;
		for (long i = 0; i < k; i++) b[i] = at(j->done + i);
		int fl = MSG_NOSIGNAL | (j->how & 2 && rand_r(&r) % 3 ? MSG_DONTWAIT : 0) | (j->how & 4 && rand_r(&r) % 4 == 0 && j->done + k < j->total ? MSG_MORE : 0);
		ssize_t w; if (j->how & 8) { struct iovec v[3] = {{b, k / 3}, {b + k / 3, k / 2}, {b + k / 3 + k / 2, k - k / 3 - k / 2}}; w = writev(j->fd, v, 3); } else w = send(j->fd, b, k, fl);
		if (w < 0) { if (errno == EAGAIN) { struct pollfd q = {j->fd, POLLOUT, 0}; if (poll(&q, 1, 10000) != 1) { j->wrong++; break; } continue; } j->wrong++; break; }
		j->done += w;
	}
	shutdown(j->fd, SHUT_WR); return 0;
}
static void *reader(void *p) {
	struct job *j = p; static __thread unsigned char b[200000]; unsigned r = j->seed; int slow = 0;
	for (;;) {
		long k = rand_r(&r) % (j->how & 1 ? 500 : sizeof b) + 1; int fl = j->how & 2 && rand_r(&r) % 2 ? MSG_DONTWAIT : 0; if (j->how & 4 && rand_r(&r) % 8 == 0) fl = MSG_PEEK;
		ssize_t g = recv(j->fd, b, k, fl);
		if (g < 0) { if (errno == EAGAIN) { struct pollfd q = {j->fd, POLLIN, 0}; if (poll(&q, 1, 10000) != 1) { j->wrong++; break; } continue; } j->wrong++; break; }
		if (g == 0) break;
		for (long i = 0; i < g; i++) if (b[i] != at(j->done + i)) { j->wrong++; break; }
		if (!(fl & MSG_PEEK)) j->done += g;
		if (j->how & 16 && ++slow % 50 == 0) usleep(2000);
	}
	return 0;
}
static volatile int stop;
static void *watcher(void *p) { while (!stop) { int s = socket(AF_PACKET, SOCK_RAW, htons(ETH_P_ALL)); if (s < 0) { *(int *)p = errno; return 0; } usleep(3000); char b[2048]; for (int i = 0; i < 20; i++) recv(s, b, sizeof b, MSG_DONTWAIT); close(s); usleep(5000); } return 0; }
// both directions at once, by four threads
static void both(const char *what, int how, long total, int six, int rcv, int watch) {
	int s[2]; if (pairs(s, six, rcv)) { OK(what, 0); return; }
	struct job j[4] = {{s[0], total, 1, how}, {s[1], total, 2, how}, {s[1], total, 3, how}, {s[0], total, 4, how}}; pthread_t t[5]; int e = 0; stop = 0; double t0 = now();
	if (watch) pthread_create(&t[4], 0, watcher, &e);
	pthread_create(&t[0], 0, writer, &j[0]); pthread_create(&t[1], 0, reader, &j[1]); pthread_create(&t[2], 0, writer, &j[2]); pthread_create(&t[3], 0, reader, &j[3]);
	for (int i = 0; i < 4; i++) pthread_join(t[i], 0);
	stop = 1; if (watch) pthread_join(t[4], 0);
	if (j[0].wrong + j[1].wrong + j[2].wrong + j[3].wrong || j[1].done != total || j[3].done != total) printf("      sent %ld %ld, read %ld %ld, wrong %ld %ld %ld %ld\n", j[0].done, j[2].done, j[1].done, j[3].done, j[0].wrong, j[1].wrong, j[2].wrong, j[3].wrong);
	OK(what, j[1].done == total && j[3].done == total && !(j[0].wrong + j[1].wrong + j[2].wrong + j[3].wrong) && !e); printf("      %.0f MB/s\n", 2.0 * total / 1e6 / (now() - t0)); close(s[0]); close(s[1]);
}
static void *late_read(void *p) { usleep(200000); char b[65536]; long n = 0; ssize_t k; while ((k = read(*(int *)p, b, sizeof b)) > 0) n += k; return (void *)n; }
int main(void) {
	signal(SIGPIPE, SIG_IGN); alarm(300); int s[2]; char b[70000]; memset(b, 7, sizeof b);
	OK("a pair", !pairs(s, 0, 0)); OK("ten bytes go", write(s[0], "0123456789", 10) == 10); int n = 0; ioctl(s[1], FIONREAD, &n); OK("all are there", n == 10); OK("a look takes none", recv(s[1], b, 4, MSG_PEEK) == 4 && !memcmp(b, "0123", 4)); OK("four", read(s[1], b, 4) == 4 && !memcmp(b, "0123", 4)); OK("the rest", read(s[1], b, 99) == 6 && !memcmp(b, "456789", 6));
	OK("nothing: EAGAIN", recv(s[1], b, 1, MSG_DONTWAIT) == -1 && errno == EAGAIN); fcntl(s[1], F_SETFL, O_NONBLOCK); OK("... with O_NONBLOCK", read(s[1], b, 1) == -1 && errno == EAGAIN); fcntl(s[1], F_SETFL, 0);
	// edge-triggered
	int e = epoll_create1(0); struct epoll_event ev = {.events = EPOLLIN | EPOLLET}, got; epoll_ctl(e, EPOLL_CTL_ADD, s[1], &ev); OK("no event yet", epoll_wait(e, &got, 1, 0) == 0); write(s[0], "a", 1); OK("an event", epoll_wait(e, &got, 1, 1000) == 1); OK("only once", epoll_wait(e, &got, 1, 0) == 0); write(s[0], "b", 1); OK("another", epoll_wait(e, &got, 1, 1000) == 1); read(s[1], b, 9); close(e);
	// low-water mark, MSG_WAITALL
	int low = 5; setsockopt(s[1], SOL_SOCKET, SO_RCVLOWAT, &low, 4); write(s[0], "abc", 3); struct pollfd q = {s[1], POLLIN, 0}; OK("three are too few", poll(&q, 1, 30) == 0); write(s[0], "de", 2); OK("five are enough", poll(&q, 1, 1000) == 1); low = 1; setsockopt(s[1], SOL_SOCKET, SO_RCVLOWAT, &low, 4); read(s[1], b, 9);
	if (!fork()) { for (int i = 0; i < 10; i++) { write(s[0], b, 7000); usleep(3000); } _exit(0); } OK("MSG_WAITALL waits for all", recv(s[1], b, 70000, MSG_WAITALL) == 70000);
	// cork
	int on = 1, off = 0; setsockopt(s[0], IPPROTO_TCP, TCP_CORK, &on, 4); write(s[0], "head", 4); OK("held back", poll(&q, 1, 50) == 0); write(s[0], "body", 4); setsockopt(s[0], IPPROTO_TCP, TCP_CORK, &off, 4); OK("then all at once", poll(&q, 1, 1000) == 1 && read(s[1], b, 99) == 8);
	send(s[0], "x", 1, MSG_MORE); OK("MSG_MORE goes after a while", poll(&q, 1, 1000) == 1 && read(s[1], b, 9) == 1);
	// full, then room again
	fcntl(s[0], F_SETFL, O_NONBLOCK); long put = 0; ssize_t k; while ((k = write(s[0], b, sizeof b)) > 0) put += k; struct pollfd o = {s[0], POLLOUT, 0}; OK("full", errno == EAGAIN && put > 60000 && poll(&o, 1, 20) == 0); long took = 0; while (took < put && (k = read(s[1], b, sizeof b)) > 0) took += k; OK("all of it can be read", took == put); OK("and there is room", poll(&o, 1, 1000) == 1); OK("nothing left", recv(s[1], b, 1, MSG_DONTWAIT) == -1); fcntl(s[0], F_SETFL, 0);
	// the end of a full connection
	fcntl(s[0], F_SETFL, O_NONBLOCK); put = 0; while ((k = write(s[0], b, sizeof b)) > 0) put += k; close(s[0]); took = 0; while ((k = read(s[1], b, sizeof b)) > 0) took += k; OK("what was written before close arrives, then the end", took == put && k == 0); OK("writing to nobody", (usleep(1000), write(s[1], "x", 1), usleep(1000), write(s[1], "x", 1)) == -1 && (errno == EPIPE || errno == ECONNRESET)); close(s[1]);
	// close with unread bytes: the other side hears of it
	pairs(s, 0, 0); write(s[0], "lost", 4); close(s[1]); usleep(2000); OK("unread bytes: reset", read(s[0], b, 1) == -1 && errno == ECONNRESET); close(s[0]);
	// a writer that sleeps because all is full
	pairs(s, 0, 0); pthread_t t; void *r; pthread_create(&t, 0, late_read, &s[1]); put = 0; double t0 = now(); for (int i = 0; i < 100; i++) put += write(s[0], b, sizeof b); shutdown(s[0], SHUT_WR); pthread_join(t, &r); OK("a sleeping writer goes on", (long)r == put && put == 7000000 && now() - t0 < 20); close(s[0]); close(s[1]);
	// receive timeout
	pairs(s, 0, 0); struct timeval tv = {0, 100000}; setsockopt(s[1], SOL_SOCKET, SO_RCVTIMEO, &tv, sizeof tv); t0 = now(); OK("SO_RCVTIMEO", read(s[1], b, 1) == -1 && errno == EAGAIN && now() - t0 > 0.09); struct tcp_info ti; socklen_t tl = sizeof ti; OK("TCP_INFO", !getsockopt(s[0], IPPROTO_TCP, TCP_INFO, &ti, &tl) && ti.tcpi_state == 1); close(s[0]); close(s[1]);
	both("large pieces", 0, 60000000, 0, 0, 0); both("small pieces", 1, 1500000, 0, 0, 0); both("without waiting", 2, 30000000, 0, 0, 0); both("MSG_MORE and looks", 4, 20000000, 0, 0, 0); both("writev, IPv6", 8, 30000000, 1, 0, 0); both("small buffers, slow reader", 16 | 2, 4000000, 0, 8192, 0); both("all together", 31 & ~1, 8000000, 1, 0, 0); both("somebody looks at the packets now and then", 2, 40000000, 0, 0, 1); both("... and small pieces", 1 | 4, 800000, 0, 0, 1);
	printf(bad ? "%d WRONG\n" : "all ok\n", bad); return bad != 0;
}
