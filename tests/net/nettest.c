/* Network and scheduler checks that run inside the guest (static binary):
 *   zig cc -target x86_64-linux-musl -static -O2 -o nettest tests/net/nettest.c
 * tests/qemu/net_test.py builds it, attaches it on a disk and runs it.
 * Every command prints "ok ..." or "FAIL ..." lines and exits 0 or 1. */
#define _GNU_SOURCE
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <net/if.h>
#include <netinet/in.h>
#include <netinet/ip.h>
#include <netinet/ip6.h>
#include <netinet/tcp.h>
#include <netinet/udp.h>
#include <netpacket/packet.h>
#include <poll.h>
#include <sched.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static int bad;
#define CHECK(c, ...) do { int c_ = !!(c); if (!c_) bad = 1; printf("%s ", c_ ? "ok  " : "FAIL"); printf(__VA_ARGS__); printf("%s\n", c_ ? "" : errno ? strerror(errno) : ""); fflush(stdout); } while (0)

static long long now_ms(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec * 1000LL + t.tv_nsec / 1000000; }
static long long now_us(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec * 1000000LL + t.tv_nsec / 1000; }
static void ms(int n) { usleep(n * 1000); }

static socklen_t addr(struct sockaddr_storage *s, const char *h, int port) {
    memset(s, 0, sizeof *s);
    struct sockaddr_in *a = (void *)s; struct sockaddr_in6 *b = (void *)s;
    char t[128]; snprintf(t, sizeof t, "%s", h);
    char *z = strchr(t, '%'); if (z) *z++ = 0;
    if (inet_pton(AF_INET, t, &a->sin_addr) == 1) { a->sin_family = AF_INET; a->sin_port = htons(port); return sizeof *a; }
    if (inet_pton(AF_INET6, t, &b->sin6_addr) != 1) { fprintf(stderr, "bad address %s\n", h); exit(2); }
    b->sin6_family = AF_INET6; b->sin6_port = htons(port); if (z) b->sin6_scope_id = if_nametoindex(z);
    return sizeof *b;
}
static int one = 1;
static int tcp_listen(const char *h, int port, int backlog, int reuse) {
    struct sockaddr_storage s; socklen_t l = addr(&s, h, port);
    int f = socket(s.ss_family, SOCK_STREAM, 0);
    if (reuse) setsockopt(f, SOL_SOCKET, SO_REUSEADDR, &one, 4);
    if (bind(f, (void *)&s, l) || listen(f, backlog)) { int e = errno; close(f); errno = e; return -1; }
    return f;
}
/* connect with a time limit; -1 and errno */
static int tcp_connect(const char *h, int port, int timeout) {
    struct sockaddr_storage s; socklen_t l = addr(&s, h, port);
    int f = socket(s.ss_family, SOCK_STREAM | SOCK_NONBLOCK, 0);
    if (f < 0) return -1;
    if (connect(f, (void *)&s, l) && errno != EINPROGRESS) { int e = errno; close(f); errno = e; return -1; }
    struct pollfd p = { f, POLLOUT, 0 };
    int e = 0; socklen_t el = 4;
    if (poll(&p, 1, timeout) <= 0) e = ETIMEDOUT; else getsockopt(f, SOL_SOCKET, SO_ERROR, &e, &el);
    if (e) { close(f); errno = e; return -1; }
    fcntl(f, F_SETFL, 0);
    return f;
}
static int local_port(int f) { struct sockaddr_storage s; socklen_t l = sizeof s; getsockname(f, (void *)&s, &l); return ntohs(((struct sockaddr_in *)&s)->sin_port); }
/* rows of /proc/net/tcp and tcp6 with this port at either end; state 0: any */
static int rows(int port, int state) {
    int n = 0; const char *fs[] = { "/proc/net/tcp", "/proc/net/tcp6" };
    for (int i = 0; i < 2; i++) {
        FILE *f = fopen(fs[i], "r"); char l[512]; if (!f) continue;
        while (fgets(l, sizeof l, f)) { unsigned a, b, st; char *p = strchr(l, ':'); if (!p) continue; if (sscanf(p + 1, "%*[^:]:%x %*[^:]:%x %x", &a, &b, &st) == 3 && (a == port || b == port) && (!state || st == state)) n++; }
        fclose(f);
    }
    return n;
}

/* ---------------------------------------------------------------- servers */

/* serve ADDR PORT [BACKLOG]: answers each connection with one line and what
 * it sends, until it closes */
static int serve(int c, char **v) {
    signal(SIGCHLD, SIG_IGN);
    int l = tcp_listen(v[0], atoi(v[1]), c > 2 ? atoi(v[2]) : 128, 1);
    if (l < 0) { perror("serve"); return 1; }
    static struct pollfd p[1000]; int n = 1; p[0] = (struct pollfd){ l, POLLIN, 0 };
    for (;;) {
        p[0].events = n < 1000 ? POLLIN : 0;
        if (poll(p, n, -1) < 0) return 1;
        for (int i = n - 1; i > 0; i--) if (p[i].revents) {
            char b[4096]; int k = recv(p[i].fd, b, sizeof b, MSG_DONTWAIT);
            if (k > 0) send(p[i].fd, b, k, MSG_NOSIGNAL); else if (k == 0 || errno != EAGAIN) { close(p[i].fd); p[i] = p[--n]; }
        }
        if (p[0].revents) { int f = accept(l, 0, 0); if (f >= 0) { send(f, "hello\n", 6, MSG_NOSIGNAL); p[n++] = (struct pollfd){ f, POLLIN, 0 }; } }
    }
}
/* udpserve ADDR PORT: echo */
static int udpserve(char **v) {
    struct sockaddr_storage s; socklen_t l = addr(&s, v[0], atoi(v[1]));
    int f = socket(s.ss_family, SOCK_DGRAM, 0); if (bind(f, (void *)&s, l)) { perror("bind"); return 1; }
    static char b[65536];
    for (;;) { l = sizeof s; int k = recvfrom(f, b, sizeof b, 0, (void *)&s, &l); if (k >= 0) sendto(f, b, k, 0, (void *)&s, l); }
}

/* ---------------------------------------------------------------- clients */

/* get ADDR PORT [MS]: connects and reads the greeting */
static int get(int c, char **v) {
    int f = tcp_connect(v[0], atoi(v[1]), c > 2 ? atoi(v[2]) : 3000);
    if (f < 0) { printf("connect: %s\n", strerror(errno)); return 1; }
    char b[64] = ""; int k = read(f, b, 63); printf("got %d %s", k, k > 0 ? b : "\n"); return k <= 0;
}
/* ask ADDR PORT SIZE: UDP request and the same answer */
static int ask(char **v) {
    struct sockaddr_storage s; socklen_t l = addr(&s, v[0], atoi(v[1])); int n = atoi(v[2]);
    int f = socket(s.ss_family, SOCK_DGRAM, 0); static char a[65536], b[65536];
    for (int i = 0; i < n; i++) a[i] = i * 7;
    if (sendto(f, a, n, 0, (void *)&s, l) != n) { perror("sendto"); return 1; }
    struct pollfd p = { f, POLLIN, 0 }; if (poll(&p, 1, 2000) != 1) { printf("no answer\n"); return 1; }
    int k = recv(f, b, sizeof b, 0); int ok = k == n && !memcmp(a, b, n); printf("%s %d\n", ok ? "answer" : "wrong answer", k); return !ok;
}
/* churn ADDR PORT N: one connection after the other; who closes first alternates */
static int churn(char **v) {
    int n = atoi(v[2]), fail = 0; long long t = now_ms(), worst = 0;
    for (int i = 0; i < n; i++) {
        long long a = now_ms(); int f = tcp_connect(v[0], atoi(v[1]), 5000); char b[64];
        if (f < 0) { if (!fail++) perror("churn"); continue; }
        if (read(f, b, 6) != 6 || write(f, "x", 1) != 1 || read(f, b, 1) != 1) fail++;
        close(f); a = now_ms() - a; if (a > worst) worst = a;
    }
    CHECK(!fail, "%d connections, %d failed, %lld ms, slowest %lld ms", n, fail, now_ms() - t, worst);
    return bad;
}
/* hold ADDR PORT PROCS PER: that many at once, each checked while all are open */
static int hold(char **v) {
    int procs = atoi(v[2]), per = atoi(v[3]); int up[2], go[2]; pipe(up); pipe(go);
    for (int i = 0; i < procs; i++) if (!fork()) {
        static int f[1000]; int e = 0; char b[8], x;
        for (int j = 0; j < per; j++) { f[j] = tcp_connect(v[0], atoi(v[1]), 20000); if (f[j] < 0) e++; else if (read(f[j], b, 6) != 6) e++; }
        x = e != 0; write(up[1], &x, 1); close(go[1]); read(go[0], &x, 1);
        for (int j = 0; j < per; j++) if (f[j] >= 0) { if (write(f[j], "y", 1) != 1 || read(f[j], b, 1) != 1 || b[0] != 'y') e++; }
        _exit(e ? 1 : 0);
    }
    int e = 0; char x; for (int i = 0; i < procs; i++) { read(up[0], &x, 1); e += x; }
    int open = rows(atoi(v[1]), 1); close(go[0]); close(go[1]);
    for (int i = 0; i < procs; i++) { int st; wait(&st); e += st != 0; }
    CHECK(!e && open >= procs * per, "%d connections at once (%d rows established), %d processes with errors", procs * per, open, e);
    return bad;
}

/* ---------------------------------------------------------------- TCP on loopback */

static void pair(int port, int *c, int *s) { int l = tcp_listen("127.0.0.1", port, 8, 1); *c = tcp_connect("127.0.0.1", port, 3000); *s = accept(l, 0, 0); close(l); }

static int states(void) {
    signal(SIGPIPE, SIG_IGN); errno = 0;
    int c, s, l, f; char b[4096]; socklen_t sl;
    /* the peer never closes: a connection closed here must not stay for ever */
    pair(7001, &c, &s); shutdown(c, SHUT_WR); ms(50); CHECK(rows(7001, 5) == 1, "FIN_WAIT_2 after shutdown"); close(c);
    { int fd = open("/proc/sys/net/ipv4/tcp_fin_timeout", O_RDONLY); int k = read(fd, b, 20); b[k > 0 ? k : 0] = 0; int t = atoi(b); if (t <= 10) { ms(t * 1000 + 500); CHECK(rows(7001, 5) == 0, "gone after tcp_fin_timeout (%d s) although the peer never closed", t); } }
    close(s);
    /* new data for a closed socket: the sender must learn it */
    pair(7002, &c, &s); close(c); ms(30); write(s, "x", 1); ms(50); int r = write(s, "y", 1); CHECK(r < 0 && (errno == EPIPE || errno == ECONNRESET), "write to a closed peer fails"); errno = 0; close(s); ms(20);
    CHECK(rows(7002, 0) == 0, "and nothing is left of it");
    /* TIME_WAIT at the side that closes first, and the port can be used again */
    pair(7003, &c, &s); close(s); ms(20); close(c); ms(50); CHECK(rows(7003, 6) == 1, "TIME_WAIT is listed");
    l = tcp_listen("127.0.0.1", 7003, 8, 1); CHECK(l >= 0, "listen again during TIME_WAIT"); close(l);
    /* SO_LINGER 0: reset */
    pair(7004, &c, &s); struct linger lg = { 1, 0 }; setsockopt(c, SOL_SOCKET, SO_LINGER, &lg, sizeof lg); close(c); ms(30);
    r = read(s, b, 1); CHECK(r < 0 && errno == ECONNRESET, "SO_LINGER 0 resets"); errno = 0; CHECK(rows(7004, 0) == 0, "and leaves no TIME_WAIT"); close(s);
    /* who may share a port */
    l = tcp_listen("0.0.0.0", 7005, 8, 1); f = tcp_listen("0.0.0.0", 7005, 8, 1); CHECK(l >= 0 && f < 0 && errno == EADDRINUSE, "two listeners with SO_REUSEADDR: the second fails"); errno = 0;
    c = tcp_connect("127.0.0.1", 7005, 1000); s = accept(l, 0, 0); close(l); l = tcp_listen("0.0.0.0", 7005, 8, 1); CHECK(l >= 0, "server restart while a connection lives"); close(l); close(c); close(s);
    { struct sockaddr_storage a; int l4 = tcp_listen("0.0.0.0", 7006, 8, 1), l6 = socket(AF_INET6, SOCK_STREAM, 0); setsockopt(l6, SOL_SOCKET, SO_REUSEADDR, &one, 4); setsockopt(l6, IPPROTO_IPV6, IPV6_V6ONLY, &one, 4);
      sl = addr(&a, "::", 7006); int x = bind(l6, (void *)&a, sl) || listen(l6, 8); CHECK(l4 >= 0 && !x, "0.0.0.0 and [::] with IPV6_V6ONLY on one port");
      c = tcp_connect("::1", 7006, 1000); s = accept(l6, 0, 0); CHECK(c >= 0 && s >= 0, "IPv6 goes to the IPv6 one"); close(c); close(s); c = tcp_connect("127.0.0.1", 7006, 1000); s = accept(l4, 0, 0); CHECK(c >= 0 && s >= 0, "IPv4 to the other"); close(c); close(s); close(l4); close(l6); }
    { struct sockaddr_storage a; int p[2], got[2] = { 0, 0 }; sl = addr(&a, "0.0.0.0", 7007); int e = 0;
      for (int i = 0; i < 2; i++) { p[i] = socket(AF_INET, SOCK_STREAM | SOCK_NONBLOCK, 0); setsockopt(p[i], SOL_SOCKET, SO_REUSEPORT, &one, 4); e |= bind(p[i], (void *)&a, sl) || listen(p[i], 64); }
      for (int i = 0; i < 60; i++) { c = tcp_connect("127.0.0.1", 7007, 1000); ms(2); for (int j = 0; j < 2; j++) { s = accept(p[j], 0, 0); if (s >= 0) { got[j]++; close(s); } } close(c); }
      errno = 0; CHECK(!e && got[0] + got[1] == 60 && got[0] > 10 && got[1] > 10, "SO_REUSEPORT shares the connections (%d + %d)", got[0], got[1]); close(p[0]); close(p[1]); }
    /* what an accepted socket takes from its listener */
    { int v = 0, idle = 33; l = tcp_listen("127.0.0.1", 7008, 8, 1); setsockopt(l, SOL_SOCKET, SO_KEEPALIVE, &one, 4); setsockopt(l, IPPROTO_TCP, TCP_KEEPIDLE, &idle, 4); setsockopt(l, IPPROTO_TCP, TCP_NODELAY, &one, 4);
      c = tcp_connect("127.0.0.1", 7008, 1000); s = accept(l, 0, 0); sl = 4; getsockopt(s, SOL_SOCKET, SO_KEEPALIVE, &v, &sl); int w = 0; getsockopt(s, IPPROTO_TCP, TCP_KEEPIDLE, &w, &sl); int n = 0; getsockopt(s, IPPROTO_TCP, TCP_NODELAY, &n, &sl);
      CHECK(v == 1 && w == 33 && n == 1, "keepalive and nodelay are inherited"); close(c); close(s); close(l); }
    /* listen backlog: more than it allows wait in SYN_SENT, then get in */
    { int q[12], n = 0; l = tcp_listen("127.0.0.1", 7009, 3, 1); for (int i = 0; i < 12; i++) { q[i] = tcp_connect("127.0.0.1", 7009, 150); n += q[i] >= 0; } CHECK(n == 4, "backlog 3 completes %d connections (as on Linux)", n); for (int i = 0; i < 12; i++) if (q[i] >= 0) close(q[i]); close(l); }
    /* a closed window for longer than the retransmission would last, then all data */
    { pair(7010, &c, &s); fcntl(c, F_SETFL, O_NONBLOCK); size_t in = 0, out = 0; unsigned x = 0; long long t = now_ms();
      while (now_ms() - t < 6000) { for (int i = 0; i < 4096; i++) b[i] = (in + i) * 31 >> 3; int k = write(c, b, 4096); if (k > 0) in += k; else ms(20); }
      fcntl(s, F_SETFL, O_NONBLOCK); t = now_ms(); while (out < in && now_ms() - t < 10000) { int k = read(s, b, 4096); if (k <= 0) { ms(1); continue; } for (int i = 0; i < k; i++) x |= (char)((out + i) * 31 >> 3) ^ b[i]; out += k; }
      errno = 0; CHECK(in > 100000 && in == out && !x, "%zu bytes after 6 s of closed window, %zu arrived in %lld ms", in, out, now_ms() - t); close(c); close(s); }
    /* bidirectional bulk with a checksum */
    { pair(7011, &c, &s); if (!fork()) { close(c); static char d[65536]; int k; while ((k = read(s, d, sizeof d)) > 0) for (int o = 0; o < k;) { int w = write(s, d + o, k - o); if (w <= 0) _exit(1); o += w; } _exit(0); } close(s);
      static char d[65536], e[65536]; size_t in = 0, out = 0, total = 32 << 20; int x = 0; fcntl(c, F_SETFL, O_NONBLOCK); long long t = now_ms();
      while (in < total && now_ms() - t < 60000) { struct pollfd p = { c, POLLIN | (out < total ? POLLOUT : 0), 0 }; poll(&p, 1, 1000);
        if (p.revents & POLLOUT) { int k = sizeof d; for (int i = 0; i < k; i++) d[i] = (out + i) % 251; k = write(c, d, k > total - out ? total - out : k); if (k > 0) out += k; }
        if (p.revents & POLLIN) { int k = read(c, e, sizeof e); for (int i = 0; i < k; i++) x |= e[i] ^ (char)((in + i) % 251); if (k > 0) in += k; } }
      errno = 0; CHECK(in == total && !x, "echo of 32 MiB in %lld ms", now_ms() - t); close(c); wait(0); }
    return bad;
}

/* ports PORT: with net.ipv4.ip_local_port_range set to ten ports */
static int ports(void) {
    int l = tcp_listen("127.0.0.1", 7020, 64, 1), m = tcp_listen("127.0.0.1", 7021, 64, 1), n = 0, k = 0, last = 0; int f[40];
    for (int i = 0; i < 12; i++) { f[i] = tcp_connect("127.0.0.1", 7020, 500); if (f[i] >= 0) n++; else last = errno; }
    CHECK(n == 10 && last == EADDRNOTAVAIL, "ten ports, ten connections, then EADDRNOTAVAIL (%d, %s)", n, strerror(last)); errno = 0;
    for (int i = 12; i < 24; i++) { f[i] = tcp_connect("127.0.0.1", 7021, 500); if (f[i] >= 0) k++; }
    errno = 0; CHECK(k == 10, "the same ports again towards another server (%d)", k);
    for (int i = 0; i < 24; i++) if (f[i] >= 0) close(f[i]);
    close(l); close(m); return bad;
}

/* keep PORT: a peer that vanished without a word is noticed. The peer's
 * packets are cut off by a rule (net_test.py loads it on "cut") */
static int keep(char **v) {
    int f = tcp_connect(v[0], atoi(v[1]), 3000), i = 1, k = 2; char b[8]; if (f < 0) { perror("connect"); return 1; }
    read(f, b, 6); setsockopt(f, SOL_SOCKET, SO_KEEPALIVE, &one, 4); setsockopt(f, IPPROTO_TCP, TCP_KEEPIDLE, &i, 4); setsockopt(f, IPPROTO_TCP, TCP_KEEPINTVL, &i, 4); setsockopt(f, IPPROTO_TCP, TCP_KEEPCNT, &k, 4);
    struct pollfd p = { f, POLLIN, 0 }; int r = poll(&p, 1, 5000); CHECK(r == 0, "a live idle peer answers the probes for 5 s"); printf("CU""T\n"); fflush(stdout);
    long long t = now_ms(); r = read(f, b, 1); CHECK(r < 0 && errno == ETIMEDOUT, "a dead one is given up after %lld ms", now_ms() - t); return bad;
}

/* ---------------------------------------------------------------- attacks */

static uint16_t sum(uint32_t s, const void *d, int n) { const uint8_t *p = d; for (; n > 1; n -= 2, p += 2) s += p[0] << 8 | p[1]; if (n) s += *p << 8; while (s >> 16) s = (s & 0xffff) + (s >> 16); return htons(~s); }
static uint32_t part(const void *d, int n) { const uint8_t *p = d; uint32_t s = 0; for (; n > 1; n -= 2, p += 2) s += p[0] << 8 | p[1]; return s; }

static int raw4(uint32_t src, const char *dst, int proto, int id, int off, const void *d, int n) {
    static int f = -1; if (f < 0) { f = socket(AF_INET, SOCK_RAW, IPPROTO_RAW); setsockopt(f, IPPROTO_IP, IP_HDRINCL, &one, 4); }
    static uint8_t b[2048]; struct iphdr *h = (void *)b; memset(h, 0, 20); h->version = 4; h->ihl = 5; h->tot_len = htons(20 + n); h->id = htons(id); h->frag_off = htons(off); h->ttl = 64; h->protocol = proto; h->saddr = src; inet_pton(AF_INET, dst, &h->daddr); h->check = sum(0, h, 20);
    memcpy(b + 20, d, n); struct sockaddr_in a = { AF_INET, 0, { h->daddr } }; return sendto(f, b, 20 + n, 0, (void *)&a, sizeof a);
}
/* flood ADDR PORT N [RATE/s]: SYNs from addresses nobody has (198.18.0.0/15) */
static int flood(int c, char **v) {
    int n = atoi(v[2]), rate = c > 3 ? atoi(v[3]) : 0, sent = 0; long long t = now_ms(); srand(1);
    uint32_t dst; inet_pton(AF_INET, v[0], &dst);
    for (int i = 0; i < n; i++) {
        uint32_t src = htonl(0xC6120000u + (rand() & 0x1ffff)); struct tcphdr h; memset(&h, 0, 20);
        h.source = htons(1024 + rand() % 60000); h.dest = htons(atoi(v[1])); h.seq = rand(); h.doff = 5; h.syn = 1; h.window = htons(1024);
        uint32_t s = part(&src, 4) + part(&dst, 4) + 6 + 20; h.check = sum(s, &h, 20);
        if (raw4(src, v[0], 6, i, 0, &h, 20) > 0) sent++;
        if (rate) while (now_ms() - t < i * 1000LL / rate) ms(1);
    }
    CHECK(sent == n, "%d SYNs in %lld ms", sent, now_ms() - t); return bad;
}
/* the same as a frame on the wire: a raw IP socket does not send fragments
 * as they are given */
static const char *wire;
static int frame4(uint32_t src, const char *dst, int proto, int id, int off, const void *d, int n) {
    static int f = -1; if (f < 0) f = socket(AF_PACKET, SOCK_RAW, htons(0x800));
    static uint8_t b[2048]; memset(b, 0xff, 6); memset(b + 6, 2, 6); b[12] = 8; b[13] = 0;
    struct iphdr *h = (void *)(b + 14); memset(h, 0, 20); h->version = 4; h->ihl = 5; h->tot_len = htons(20 + n); h->id = htons(id); h->frag_off = htons(off); h->ttl = 64; h->protocol = proto; h->saddr = src; inet_pton(AF_INET, dst, &h->daddr); h->check = sum(0, h, 20);
    memcpy(b + 34, d, n); struct sockaddr_ll a = { AF_PACKET, htons(0x800), if_nametoindex(wire), 0, 0, 6 }; memset(a.sll_addr, 0xff, 6);
    int r = sendto(f, b, 34 + n, 0, (void *)&a, sizeof a); if (r < 0) { perror("frame"); exit(1); } return r;
}
/* evil4 SRC DST IFACE: fragments that broke reassembly (the target must survive) */
static int evil4(char **v) {
    uint32_t src; inet_pton(AF_INET, v[0], &src); static uint8_t d[1480]; int id = 100; wire = v[2];
    frame4(src, v[1], 17, ++id, 100, d, 8); frame4(src, v[1], 17, id, 1, d, 8);                              /* end at 16, then data at 800 */
    frame4(src, v[1], 17, ++id, 0x2000 | 100, d, 8); frame4(src, v[1], 17, id, 1, d, 8);
    frame4(src, v[1], 17, ++id, 0x2000, d, 64); frame4(src, v[1], 17, id, 4, d, 64);                           /* overlap */
    frame4(src, v[1], 17, ++id, 0x2000, d, 8); frame4(src, v[1], 17, id, 0x2000, d, 8); frame4(src, v[1], 17, id, 2, d, 8); /* repeats counted twice */
    frame4(src, v[1], 17, ++id, 0x1fff, d, 1480); frame4(src, v[1], 1, ++id, 0x3fff, d, 1480);                 /* beyond 64 KiB */
    srand(3); for (int i = 0; i < 4000; i++) frame4(src, v[1], rand() % 2 ? 17 : 6, 1000 + rand() % 40, (rand() % 2 ? 0x2000 : 0) | rand() % (1 << rand() % 13), d, 1 + rand() % 600);
    for (int i = 0; i < 8000; i++) frame4(src, v[1], 17, i, 0x2001, d, 1480); /* 12 MB that never complete */
    printf("ok   sent\n"); return 0;
}
/* evil6 DST: the same with IPv6 fragment headers, over a raw socket */
static int evil6(char **v) {
    struct sockaddr_storage a; socklen_t l = addr(&a, v[0], 0); int f = socket(AF_INET6, SOCK_RAW, 44); if (f < 0) { perror("socket"); return 1; }
    static uint8_t b[1400]; struct ip6_frag *h = (void *)b; srand(4); int e = 0;
    for (int i = 0; i < 6000; i++) { h->ip6f_nxt = (int[]){ 17, 6, 58, 44, 0, 60 }[rand() % 6]; h->ip6f_reserved = 0; h->ip6f_offlg = htons((rand() % (1 << rand() % 14)) << 3 | rand() % 2); h->ip6f_ident = rand() % 50; for (int j = 8; j < 64; j++) b[j] = rand(); if (sendto(f, b, 8 + rand() % 1300, 0, (void *)&a, l) < 0) e++; }
    CHECK(!e, "sent"); return bad;
}
/* martian VICTIM: packets that claim to come from the victim itself or from
 * loopback. Any answer would be to the victim's own port 7030 (its counter
 * is read there) */
static int martian(char **v) {
    const char *from[] = { "127.0.0.1", v[0], "224.0.0.1" }; char msg[8 + 5];
    for (int i = 0; i < 3; i++) { uint32_t s, d; inet_pton(AF_INET, from[i], &s); inet_pton(AF_INET, v[0], &d); struct udphdr *u = (void *)msg; u->source = htons(9); u->dest = htons(7030); u->len = htons(13); u->check = 0; memcpy(msg + 8, "MARS\n", 5); raw4(s, v[0], 17, 5 + i, 0, msg, 13); }
    printf("ok   sent\n"); return 0;
}
/* listen for datagrams: count MS */
static int count(char **v) { struct sockaddr_storage s; socklen_t l = addr(&s, "0.0.0.0", atoi(v[0])); int f = socket(AF_INET, SOCK_DGRAM, 0), n = 0; char b[100]; bind(f, (void *)&s, l); printf("READ""Y\n"); fflush(stdout); long long t = now_ms(); while (now_ms() - t < atoi(v[1])) { struct pollfd p = { f, POLLIN, 0 }; if (poll(&p, 1, 100) == 1 && recv(f, b, 100, 0) >= 0) n++; } printf("counted %d\n", n); return 0; }
/* udpfill: empty datagrams nobody reads must not eat the memory */
static int udpfill(void) {
    struct sockaddr_storage s; socklen_t l = addr(&s, "127.0.0.1", 7031); int f = socket(AF_INET, SOCK_DGRAM, 0), g = socket(AF_INET, SOCK_DGRAM, 0), n = 0; char b[8]; bind(f, (void *)&s, l);
    for (int i = 0; i < 50000; i++) sendto(g, "", 0, 0, (void *)&s, l);
    fcntl(f, F_SETFL, O_NONBLOCK); while (recv(f, b, 8, 0) >= 0) n++;
    errno = 0; CHECK(n > 100 && n < 5000, "50000 empty datagrams sent, %d were kept", n); return bad;
}

/* ---------------------------------------------------------------- scheduler */

static int cmp(const void *a, const void *b) { long long x = *(long long *)a - *(long long *)b; return x < 0 ? -1 : x > 0; }
/* latency [HOGS]: how late a task wakes up from sleep while others compute,
 * and how the CPU is shared with two tasks that wake each other all the time */
static int latency(int c, char **v) {
    int hogs = c ? atoi(v[0]) : 1; cpu_set_t m; CPU_ZERO(&m); CPU_SET(0, &m); sched_setaffinity(0, sizeof m, &m); pid_t p[8]; int pp[2]; pipe(pp);
    for (int i = 0; i < hogs; i++) if (!(p[i] = fork())) for (volatile long x = 0;; x++) ;
    static long long t[300]; ms(100);
    for (int i = 0; i < 300; i++) { ms(3); long long a = now_us(); usleep(2000); t[i] = now_us() - a - 2000; }
    qsort(t, 300, 8, cmp); printf("wake-up delay with %d hogs: median %lld us, 90%% %lld us, worst %lld us\n", hogs, t[150], t[270], t[299]);
    for (int i = 0; i < hogs; i++) { kill(p[i], 9); waitpid(p[i], 0, 0); }
    /* ping-pong next to two hogs that count what they get */
    int a[2], b[2]; pipe(a); pipe(b); pid_t q = fork(); if (!q) { char x; while (read(a[0], &x, 1) == 1) write(b[1], &x, 1); _exit(0); }
    for (int i = 0; i < 2; i++) if (!(p[i] = fork())) { long long s = now_us(), got = 0, l = s; for (;;) { long long n = now_us(); if (n - l < 500) got += n - l; l = n; if (n - s > 3000000) { write(pp[1], &got, 8); _exit(0); } } }
    long long s = now_ms(), g[2] = { 0, 0 }; long n = 0; char x = 1; while (now_ms() - s < 3000) { write(a[1], &x, 1); read(b[0], &x, 1); n++; }
    read(pp[0], &g[0], 8); read(pp[0], &g[1], 8); kill(q, 9); wait(0); wait(0); wait(0);
    printf("ping-pong %ld rounds/s; the hogs got %lld and %lld ms of 3000\n", n / 3, g[0] / 1000, g[1] / 1000);
    CHECK(g[0] > 200000 && g[1] > 200000, "no task starves"); return bad;
}
/* storm: a program that forks all the time must not starve a computing one */
static int storm(void) {
    int pp[2]; pipe(pp); pid_t q = fork(); if (!q) for (;;) { pid_t k = fork(); if (!k) { for (volatile int i = 0; i < 200000; i++) ; _exit(0); } waitpid(k, 0, WNOHANG); usleep(200); while (waitpid(-1, 0, WNOHANG) > 0) ; }
    pid_t h = fork(); if (!h) { long long s = now_us(), got = 0, l = s; for (;;) { long long n = now_us(); if (n - l < 500) got += n - l; l = n; if (n - s > 3000000) { write(pp[1], &got, 8); _exit(0); } } }
    long long g = 0; struct pollfd p = { pp[0], POLLIN, 0 }; if (poll(&p, 1, 20000) == 1) read(pp[0], &g, 8); kill(q, 9); kill(h, 9);
    errno = 0; CHECK(g > 200000, "next to a fork storm a computing task got %lld of 3000 ms", g / 1000); return bad;
}
/* dirty FILE MB: longest single write(2) while a file grows */
static int dirty(char **v) {
    int f = open(v[0], O_CREAT | O_TRUNC | O_WRONLY, 0644); static char b[65536]; long long w = 0, t0 = now_ms(); int n = atoi(v[1]) * 16, stalls = 0;
    for (int i = 0; i < n; i++) { memset(b, i, sizeof b); long long a = now_us(); if (write(f, b, sizeof b) != sizeof b) { perror("write"); return 1; } a = now_us() - a; if (a > w) w = a; if (a > 20000) stalls++; }
    printf("%s MiB in %lld ms, %d writes stalled, longest %lld ms\n", v[1], now_ms() - t0, stalls, w / 1000); return 0;
}

int main(int c, char **v) {
    if (c < 2) return 2;
    const char *k = v[1]; c -= 2; v += 2;
#define DO(name, n, call) if (!strcmp(k, name)) { if (c < n) return 2; return call; }
    DO("serve", 2, serve(c, v)) DO("udpserve", 2, udpserve(v)) DO("get", 2, get(c, v)) DO("ask", 3, ask(v)) DO("churn", 3, churn(v)) DO("hold", 4, hold(v))
    DO("states", 0, states()) DO("ports", 0, ports()) DO("keep", 2, keep(v)) DO("flood", 3, flood(c, v)) DO("evil4", 3, evil4(v)) DO("evil6", 1, evil6(v))
    DO("martian", 1, martian(v)) DO("count", 2, count(v)) DO("udpfill", 0, udpfill()) DO("latency", 0, latency(c, v)) DO("storm", 0, storm()) DO("dirty", 2, dirty(v))
    if (!strcmp(k, "rows")) { printf("%d\n", rows(atoi(v[0]), c > 1 ? strtol(v[1], 0, 16) : 0)); return 0; }
    return 2;
}
