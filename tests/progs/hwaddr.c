/* hwaddr IFACE: another address for a network card, as NetworkManager gives a wireless one while it looks for
 * networks. It is taken at once, the card's own stays known (ethtool -P, IFLA_PERM_ADDRESS), and comes back. */
#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <net/if.h>
#include <sys/ioctl.h>
#include <sys/socket.h>
#include <linux/netlink.h>
#include <linux/rtnetlink.h>

static int fd, idx;
static const char *name;

static int set(const unsigned char *a) {
	struct { struct nlmsghdr h; struct ifinfomsg i; struct rtattr r; unsigned char a[8]; } q = { 0 };
	struct { struct nlmsghdr h; struct nlmsgerr e; char more[256]; } r;
	q.h = (struct nlmsghdr){ sizeof q - 2, RTM_SETLINK, NLM_F_REQUEST | NLM_F_ACK, 1, 0 };
	q.i.ifi_index = idx; q.r.rta_len = 4 + 6; q.r.rta_type = IFLA_ADDRESS; memcpy(q.a, a, 6);
	if (send(fd, &q, q.h.nlmsg_len, 0) < 0 || recv(fd, &r, sizeof r, 0) < 0) return -1;
	return r.e.error;
}
static void now(unsigned char *a) {
	struct ifreq r = { 0 }; int s = socket(AF_INET, SOCK_DGRAM, 0);
	strcpy(r.ifr_name, name); ioctl(s, SIOCGIFHWADDR, &r); memcpy(a, r.ifr_hwaddr.sa_data, 6); close(s);
}
static void own(unsigned char *a) {
	struct { unsigned cmd, size; unsigned char d[8]; } p = { 0x20, 6, { 0 } };
	struct ifreq r = { 0 }; int s = socket(AF_INET, SOCK_DGRAM, 0);
	strcpy(r.ifr_name, name); r.ifr_data = (char *)&p; ioctl(s, 0x8946, &r); memcpy(a, p.d, 6); close(s);
}
static int bad;
static void say(const char *what, int ok) { printf("%s: %s\n", what, ok ? "ok" : "WRONG"); bad |= !ok; }

int main(int n, char **v) {
	unsigned char was[6], is[6], other[6] = { 2, 0x11, 0x22, 0x33, 0x44, 0x55 }, many[6] = { 1, 0, 0x5e, 0, 0, 1 };
	name = n > 1 ? v[1] : "wlan0"; idx = if_nametoindex(name);
	fd = socket(AF_NETLINK, SOCK_RAW, NETLINK_ROUTE);
	/* (a card may have to start before it knows its own) */
	for (int k = 0; k < 40; k++) { now(was); if (memcmp(was, "\0\0\0\0\0\0", 6)) break; usleep(500000); }
	own(is); say("its own", !memcmp(was, is, 6) && (was[0] | was[1] | was[2] | was[3] | was[4] | was[5]));
	say("another is taken", set(other) == 0); now(is); say("it has it", !memcmp(is, other, 6));
	sleep(2); now(is); say("and keeps it", !memcmp(is, other, 6));
	own(is); say("its own is still known", !memcmp(is, was, 6));
	say("one for many is refused", set(many) == -99);
	if (n < 3) { say("back to its own", set(was) == 0); now(is); say("it has that", !memcmp(is, was, 6)); }
	puts(bad ? "HWADDR-WRONG" : "HWADDR-OK");
	return bad;
}
