/* uevent [SECONDS]: prints the kernel's messages about devices, both kinds */
#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <poll.h>
#include <sys/socket.h>
#include <arpa/inet.h>
#include <linux/netlink.h>
int main(int argc, char **argv)
{
	int secs = argc > 1 ? atoi(argv[1]) : 5, s[2], n = 0;
	for (int i = 0; i < 2; i++) {
		struct sockaddr_nl a = { .nl_family = AF_NETLINK, .nl_groups = i + 1 };
		int one = 1;
		s[i] = socket(AF_NETLINK, SOCK_RAW | SOCK_CLOEXEC, NETLINK_KOBJECT_UEVENT);
		if (s[i] < 0 || bind(s[i], (void *)&a, sizeof a)) { perror("netlink"); return 1; }
		setsockopt(s[i], SOL_SOCKET, SO_PASSCRED, &one, sizeof one);
	}
	printf("listening\n"); fflush(stdout);
	struct pollfd p[2] = { { s[0], POLLIN }, { s[1], POLLIN } };
	while (poll(p, 2, secs * 1000) > 0)
		for (int i = 0; i < 2; i++) {
			if (!(p[i].revents & POLLIN)) continue;
			char b[4096], c[256];
			struct sockaddr_nl a;
			struct iovec v = { b, sizeof b - 1 };
			struct msghdr m = { .msg_name = &a, .msg_namelen = sizeof a, .msg_iov = &v, .msg_iovlen = 1, .msg_control = c, .msg_controllen = sizeof c };
			ssize_t k = recvmsg(s[i], &m, 0);
			if (k <= 0) { perror("recvmsg"); return 1; }
			struct cmsghdr *h = CMSG_FIRSTHDR(&m);
			struct ucred *u = h && h->cmsg_type == SCM_CREDENTIALS ? (void *)CMSG_DATA(h) : NULL;
			char *t = b, *e = b + k;
			if (i == 1) {
				unsigned *w = (void *)b;
				if (strcmp(b, "libudev") || ntohl(w[2]) != 0xfeedcafe || w[4] + w[5] != k) { printf("bad header\n"); return 1; }
				t = b + w[4];
			}
			printf("group %d pid %d uid %d:", a.nl_groups, a.nl_pid, u ? (int)u->uid : -1);
			for (; t < e; t += strlen(t) + 1) printf(" %s", t);
			printf("\n"); fflush(stdout); n++;
		}
	printf("%d messages\n", n);
	return 0;
}
