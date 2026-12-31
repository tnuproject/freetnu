/* Rings of AF_PACKET, times of arrival, what ICMP says, headers of one's own. */
#define _GNU_SOURCE
#include <time.h>
#include <sys/time.h>
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <linux/errqueue.h>
#include <linux/if_ether.h>
#include <linux/if_packet.h>
#include <net/if.h>
#include <netinet/ip.h>
#include <netinet/ip_icmp.h>
#include <netinet/udp.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <time.h>
#include <unistd.h>

static int bad;
#define ok(c, ...) do { int _c = !!(c); if (!_c) bad++; printf(_c ? "ok: " : "WRONG: "); printf(__VA_ARGS__); if (!_c) printf(" (%s)", strerror(errno)); puts(""); fflush(stdout); } while (0)

static struct sockaddr_in at(const char *ip, int port) { struct sockaddr_in a = { .sin_family = AF_INET, .sin_port = htons(port) }; inet_pton(AF_INET, ip, &a.sin_addr); return a; }

static void send_some(int n, int len) {
	int s = socket(AF_INET, SOCK_DGRAM, 0);
	struct sockaddr_in a = at("127.0.0.1", 4000);
	char b[2000];
	memset(b, 'x', sizeof b);
	for (int i = 0; i < n; i++) { b[0] = i; sendto(s, b, len, 0, (void *)&a, sizeof a); }
	close(s);
}
/* one of ours in a frame with a link header? */
static int ours(unsigned char *p, int len, int want) {
	if (len < 14 + 28 + 2) return 0;
	struct iphdr *ip = (void *)(p + 14);
	struct udphdr *u = (void *)(p + 14 + 20);
	return ip->version == 4 && ip->protocol == 17 && u->dest == htons(4000) && ntohs(u->len) == want + 8 && p[14 + 28 + 1] == 'x';
}

static void ring(int ver) {
	int s = socket(AF_PACKET, SOCK_RAW, htons(ETH_P_ALL)), i;
	ok(s >= 0, "packet socket");
	struct sockaddr_ll l = { .sll_family = AF_PACKET, .sll_protocol = htons(ETH_P_ALL), .sll_ifindex = if_nametoindex("lo") };
	ok(l.sll_ifindex > 0, "there is a lo");
	ok(!setsockopt(s, SOL_PACKET, PACKET_VERSION, &ver, sizeof ver), "version %d", ver + 1);
	int on = 1;
	ok(!setsockopt(s, SOL_PACKET, PACKET_IGNORE_OUTGOING, &on, sizeof on), "PACKET_IGNORE_OUTGOING");
	struct tpacket_req3 r = { .tp_block_size = 16384, .tp_block_nr = 4, .tp_frame_size = 2048, .tp_frame_nr = 32, .tp_retire_blk_tov = 50 };
	ok(!setsockopt(s, SOL_PACKET, PACKET_RX_RING, &r, ver == TPACKET_V3 ? sizeof r : sizeof(struct tpacket_req)), "ring");
	unsigned char *m = mmap(0, 65536, PROT_READ | PROT_WRITE, MAP_SHARED, s, 0);
	ok(m != MAP_FAILED, "its memory");
	if (m == MAP_FAILED) return;
	ok(!bind(s, (void *)&l, sizeof l), "bind");
	struct tpacket_stats_v3 st;
	socklen_t sl = sizeof st;
	getsockopt(s, SOL_PACKET, PACKET_STATISTICS, &st, &sl);
	struct pollfd p = { .fd = s, .events = POLLIN };
	ok(poll(&p, 1, 0) == 0, "nothing there yet");
	send_some(12, 300);
	int seen = 0, times = 0, from = 0;
	for (int block = 0, frame = 0, t = 0; seen < 12 && t < 40; t++) {
		if (poll(&p, 1, 100) <= 0) continue;
		if (ver == TPACKET_V3) {
			struct tpacket_block_desc *d = (void *)(m + block * 16384);
			if (!(d->hdr.bh1.block_status & TP_STATUS_USER)) continue;
			struct tpacket3_hdr *h = (void *)((char *)d + d->hdr.bh1.offset_to_first_pkt);
			for (i = 0; i < d->hdr.bh1.num_pkts; i++) {
				if (ours((unsigned char *)h + h->tp_mac, h->tp_snaplen, 300)) { seen++; times += labs((long)h->tp_sec - time(0)) < 5; }
				from += ((struct sockaddr_ll *)((char *)h + TPACKET_ALIGN(sizeof *h)))->sll_ifindex == l.sll_ifindex;
				h = (void *)((char *)h + h->tp_next_offset);
			}
			d->hdr.bh1.block_status = 0;
			block = (block + 1) % 4;
		} else {
			for (;;) {
				struct tpacket2_hdr *h = (void *)(m + frame * 2048);
				if (!(h->tp_status & TP_STATUS_USER)) break;
				if (ours((unsigned char *)h + h->tp_mac, h->tp_snaplen, 300)) { seen++; times += labs((long)h->tp_sec - time(0)) < 5; }
				from += ((struct sockaddr_ll *)((char *)h + TPACKET_ALIGN(sizeof *h)))->sll_ifindex == l.sll_ifindex;
				h->tp_status = 0;
				frame = (frame + 1) % 32;
			}
		}
	}
	ok(seen == 12 && times == 12 && from >= 12, "%d packets in the ring, %d with the time, %d with the interface", seen, times, from);
	sl = sizeof st;
	ok(!getsockopt(s, SOL_PACKET, PACKET_STATISTICS, &st, &sl) && st.tp_packets >= 12 && st.tp_drops == 0, "%u counted, %u lost", st.tp_packets, st.tp_drops);
	send_some(200, 1200);
	usleep(100000);
	sl = sizeof st;
	getsockopt(s, SOL_PACKET, PACKET_STATISTICS, &st, &sl);
	ok(st.tp_drops > 0, "a full ring loses: %u of %u", st.tp_drops, st.tp_packets);
	munmap(m, 65536);
	close(s);
}

static void times(void) {
	int s = socket(AF_INET, SOCK_DGRAM, 0), on = 1;
	struct sockaddr_in a = at("127.0.0.1", 4001);
	bind(s, (void *)&a, sizeof a);
	ok(!setsockopt(s, SOL_SOCKET, SO_TIMESTAMPNS, &on, sizeof on), "SO_TIMESTAMPNS");
	sendto(s, "hello", 5, 0, (void *)&a, sizeof a);
	char b[100], c[200];
	struct iovec v = { b, sizeof b };
	struct msghdr m = { .msg_iov = &v, .msg_iovlen = 1, .msg_control = c, .msg_controllen = sizeof c };
	int n = recvmsg(s, &m, 0);
	struct cmsghdr *h = CMSG_FIRSTHDR(&m);
	struct timespec now;
	clock_gettime(CLOCK_REALTIME, &now);
	ok(n == 5 && h && h->cmsg_type == SCM_TIMESTAMPNS && labs(((struct timespec *)CMSG_DATA(h))->tv_sec - now.tv_sec) < 3, "the time of arrival");
	close(s);
}

static void errors(void) {
	int s = socket(AF_INET, SOCK_DGRAM, 0), on = 1;
	struct sockaddr_in a = at("127.0.0.1", 4999), from;
	ok(!setsockopt(s, IPPROTO_IP, IP_RECVERR, &on, sizeof on), "IP_RECVERR");
	ok(sendto(s, "anybody", 7, 0, (void *)&a, sizeof a) == 7, "to a closed port");
	struct pollfd p = { .fd = s, .events = POLLIN };
	ok(poll(&p, 1, 1000) == 1 && p.revents & POLLERR, "POLLERR (%x)", p.revents);
	char b[100], c[200];
	struct iovec v = { b, sizeof b };
	struct msghdr m = { .msg_name = &from, .msg_namelen = sizeof from, .msg_iov = &v, .msg_iovlen = 1, .msg_control = c, .msg_controllen = sizeof c };
	int n = recvmsg(s, &m, MSG_ERRQUEUE);
	struct cmsghdr *h = CMSG_FIRSTHDR(&m);
	struct sock_extended_err *e = h ? (void *)CMSG_DATA(h) : 0;
	ok(n == 7 && !memcmp(b, "anybody", 7) && from.sin_port == htons(4999), "the message comes back (%d)", n);
	ok(e && h->cmsg_type == IP_RECVERR && e->ee_errno == ECONNREFUSED && e->ee_origin == SO_EE_ORIGIN_ICMP && e->ee_type == 3 && e->ee_code == 3
		&& ((struct sockaddr_in *)SO_EE_OFFENDER(e))->sin_addr.s_addr == a.sin_addr.s_addr, "who refused it, and why");
	ok(m.msg_flags & MSG_ERRQUEUE, "MSG_ERRQUEUE");
	ok(recvmsg(s, &m, MSG_ERRQUEUE) < 0 && errno == EAGAIN, "no more");
	p.revents = 0;
	ok(poll(&p, 1, 0) == 0, "and no error left (%x)", p.revents);
	int pm = IP_PMTUDISC_DO;
	setsockopt(s, IPPROTO_IP, IP_MTU_DISCOVER, &pm, sizeof pm);
	static char big[65000];
	struct ifreq r = { .ifr_name = "lo" };
	ioctl(s, SIOCGIFMTU, &r);
	if (r.ifr_mtu < 60000) ok(sendto(s, big, sizeof big, 0, (void *)&a, sizeof a) < 0 && errno == EMSGSIZE, "EMSGSIZE");
	close(s);
	s = socket(AF_INET, SOCK_DGRAM, 0);
	sendto(s, "anybody", 7, 0, (void *)&a, sizeof a);
	usleep(20000);
	ok(sendto(s, "anybody", 7, 0, (void *)&a, sizeof a) == 7, "who does not ask is not told");
	close(s);
}

static void header(void) {
	int s = socket(AF_INET, SOCK_RAW, IPPROTO_RAW), r = socket(AF_INET, SOCK_RAW, 253);
	struct { struct iphdr ip; char d[8]; } p = { .ip = { .ihl = 5, .version = 4, .tos = 0x48, .id = htons(0x1234), .ttl = 77, .protocol = 253 }, .d = "content" };
	struct sockaddr_in a = at("127.0.0.1", 0);
	p.ip.saddr = inet_addr("127.0.0.5");
	p.ip.daddr = a.sin_addr.s_addr;
	ok(sendto(s, &p, sizeof p, 0, (void *)&a, sizeof a) == sizeof p, "a header of one's own");
	struct timeval t = { 1, 0 };
	setsockopt(r, SOL_SOCKET, SO_RCVTIMEO, &t, sizeof t);
	char b[200];
	int n = recv(r, b, sizeof b, 0);
	struct iphdr *h = (void *)b;
	ok(n == sizeof p && h->tos == 0x48 && h->id == htons(0x1234) && h->ttl == 77 && h->saddr == p.ip.saddr && !memcmp(b + 20, "content", 7), "arrives as it was made (%d, tos %x, id %x, ttl %d)", n, h->tos, ntohs(h->id), h->ttl);
	close(s); close(r);
}

static void devices(const char *path) {
	struct stat st;
	unsigned long long x[32]; /* struct statx: the number of the mount is at 144 */
	char line[1024];
	unsigned id, up, a, b, found = 0;
	stat(path, &st);
	syscall(SYS_statx, AT_FDCWD, path, 0, 0x1000, x);
	FILE *f = fopen("/proc/self/mountinfo", "r");
	while (fgets(line, sizeof line, f)) if (sscanf(line, "%u %u %u:%u", &id, &up, &a, &b) == 4 && id == x[18]) { found = 1; break; }
	fclose(f);
	ok(found && a == (st.st_dev >> 8 & 0xfff) && b == ((st.st_dev & 0xff) | (st.st_dev >> 12 & 0xfff00)), "%s is on device %u:%u", path, a, b);
}

int main(void) {
	ring(TPACKET_V2);
	ring(TPACKET_V3);
	times();
	errors();
	header();
	devices("/");
	devices("/proc/self/stat");
	devices("/tmp");
	devices("/dev/null");
	devices("/sys");
	printf(bad ? "%d WRONG\n" : "all well\n", bad);
	return bad;
}
