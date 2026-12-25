// recv: SO_PEEK_OFF, MSG_WAITALL, MSG_TRUNC, SO_RCVLOWAT, recvmmsg, and
// options that must not be accepted when nothing comes of them.
#define _GNU_SOURCE
#include <arpa/inet.h>
#include <errno.h>
#include <netinet/in.h>
#include <netinet/tcp.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <sys/un.h>
#include <sys/wait.h>
#include <unistd.h>
static int bad;
#define T(name, c) do { if (c) printf("ok %s\n", name); else { printf("BAD %s (errno %d %s)\n", name, errno, strerror(errno)); bad++; } } while (0)
static void pair(int tcp, int *a, int *b) {
	if (!tcp) { int s[2]; socketpair(AF_UNIX, SOCK_STREAM, 0, s); *a = s[0]; *b = s[1]; return; }
	int l = socket(AF_INET, SOCK_STREAM, 0); struct sockaddr_in in = { .sin_family = AF_INET, .sin_addr.s_addr = htonl(INADDR_LOOPBACK) }; socklen_t n = sizeof in;
	bind(l, (void *)&in, n); listen(l, 1); getsockname(l, (void *)&in, &n);
	*a = socket(AF_INET, SOCK_STREAM, 0); connect(*a, (void *)&in, n); *b = accept(l, 0, 0); close(l);
}
static void all(int fd, const char *p, size_t n) { while (n) { ssize_t k = write(fd, p, n); if (k <= 0) _exit(3); p += k; n -= k; } }
static void settle(int fd, int n) { struct pollfd p = { fd, POLLIN, 0 }; for (int i = 0; i < 100; i++) { char b[64]; poll(&p, 1, 1000); if (recv(fd, b, sizeof b, MSG_PEEK | MSG_DONTWAIT) >= n) return; usleep(10000); } }
static void stream(int tcp) {
	int a, b, on; char buf[64]; pair(tcp, &a, &b);
	printf("-- %s\n", tcp ? "tcp" : "unix");
	write(a, "abcdefghij", 10); settle(b, 10);
	T("peek", recv(b, buf, 4, MSG_PEEK) == 4 && !memcmp(buf, "abcd", 4) && recv(b, buf, 4, MSG_PEEK) == 4 && !memcmp(buf, "abcd", 4));
	on = 0; T("SO_PEEK_OFF", !setsockopt(b, SOL_SOCKET, 42, &on, 4));
	T("peek goes on", recv(b, buf, 4, MSG_PEEK) == 4 && !memcmp(buf, "abcd", 4) && recv(b, buf, 4, MSG_PEEK) == 4 && !memcmp(buf, "efgh", 4));
	T("read moves it", recv(b, buf, 3, 0) == 3 && !memcmp(buf, "abc", 3) && recv(b, buf, 9, MSG_PEEK) == 2 && !memcmp(buf, "ij", 2));
	errno = 0; T("nothing further", recv(b, buf, 9, MSG_PEEK | MSG_DONTWAIT) < 0 && errno == EAGAIN);
	on = -1; T("off", !setsockopt(b, SOL_SOCKET, 42, &on, 4) && recv(b, buf, 9, MSG_PEEK) == 7 && !memcmp(buf, "defghij", 7));
	if (tcp) T("MSG_TRUNC drops", recv(b, 0, 5, MSG_TRUNC) == 5 && recv(b, buf, 9, 0) == 2 && !memcmp(buf, "ij", 2)); else recv(b, buf, 9, 0);
	size_t big = 9 << 20; char *x = malloc(big), *y = malloc(big); for (size_t i = 0; i < big; i++) x[i] = i * 7 + (i >> 9);
	pid_t p = fork(); if (!p) { all(a, x, 100); usleep(50000); all(a, x + 100, 900); usleep(50000); all(a, x, big); all(a, "end", 3); _exit(0); }
	T("MSG_WAITALL", recv(b, y, 1000, MSG_WAITALL) == 1000 && !memcmp(x, y, 1000));
	T("MSG_WAITALL, 9 MB", recv(b, y, big, MSG_WAITALL) == (ssize_t)big && !memcmp(x, y, big));
	waitpid(p, 0, 0); close(a);
	T("MSG_WAITALL to the end", recv(b, y, 100, MSG_WAITALL) == 3 && !memcmp(y, "end", 3) && recv(b, y, 100, MSG_WAITALL) == 0);
	close(b); pair(tcp, &a, &b);
	on = 5; T("SO_RCVLOWAT", !setsockopt(b, SOL_SOCKET, SO_RCVLOWAT, &on, 4)); struct pollfd pf = { b, POLLIN, 0 };
	write(a, "123", 3); int early = poll(&pf, 1, 100); write(a, "45", 2); T("low water", !early && poll(&pf, 1, 1000) == 1);
	struct iovec v[2] = { { buf, 2 }, { buf + 32, 30 } }; struct msghdr m = { .msg_iov = v, .msg_iovlen = 2 };
	T("recvmsg in pieces", recvmsg(b, &m, 0) == 5 && !memcmp(buf, "12", 2) && !memcmp(buf + 32, "345", 3));
	close(a); close(b); free(x); free(y);
}
int main(void) {
	setvbuf(stdout, 0, _IOLBF, 0);
	stream(1); stream(0);
	int s[2], on = 1; socketpair(AF_UNIX, SOCK_DGRAM, 0, s); send(s[0], "one", 3, 0); send(s[0], "two2", 4, 0); send(s[0], "three", 5, 0);
	char b[4][8]; struct iovec v[4]; struct mmsghdr m[4] = { 0 }; for (int i = 0; i < 4; i++) { v[i] = (struct iovec){ b[i], 8 }; m[i].msg_hdr.msg_iov = &v[i]; m[i].msg_hdr.msg_iovlen = 1; }
	T("recvmmsg", recvmmsg(s[1], m, 4, MSG_WAITFORONE, 0) == 3 && m[0].msg_len == 3 && m[1].msg_len == 4 && m[2].msg_len == 5 && !memcmp(b[2], "three", 5));
	int t = socket(AF_INET, SOCK_STREAM, 0), u = socket(AF_INET, SOCK_DGRAM, 0);
	errno = 0; T("no kernel TLS", setsockopt(t, 6, 31, "tls", 4) < 0 && errno == ENOENT);
	errno = 0; T("no zero-copy sends", setsockopt(t, 1, 60, &on, 4) < 0 && errno == ENOPROTOOPT);
	errno = 0; T("no segmentation of UDP", setsockopt(u, 17, 103, &on, 4) < 0 && errno == ENOPROTOOPT);
	char cc[16] = ""; socklen_t n = 16; T("congestion control", !getsockopt(t, 6, TCP_CONGESTION, cc, &n) && !strcmp(cc, "reno") && !setsockopt(t, 6, TCP_CONGESTION, "reno", 4) && setsockopt(t, 6, TCP_CONGESTION, "bbr", 3) < 0);
	printf(bad ? "%d BAD\n" : "all ok\n", bad);
	return bad != 0;
}
