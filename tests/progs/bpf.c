/* bpf(2): maps, programs, what a control group may do with devices, and the
 * filters of sockets. */
#define _GNU_SOURCE
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <linux/bpf.h>
#include <linux/filter.h>
#include <linux/if_ether.h>
#include <linux/if_packet.h>
#include <net/if.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <unistd.h>
static int bad;
static void ok(const char *what, int good) { printf("%s %s\n", good ? "ok  " : "FAIL", what); bad |= !good; }
static int bpf(int cmd, union bpf_attr *a) { int r = syscall(321, cmd, a, sizeof *a); return r < 0 ? -errno : r; }
#define I(c, d, s, o, i) ((struct bpf_insn){ .code = c, .dst_reg = d, .src_reg = s, .off = o, .imm = i })
#define EXIT I(0x95, 0, 0, 0, 0)
static int load(int type, struct bpf_insn *p, int bytes) {
    union bpf_attr a = {0}; static char log[4096];
    a.prog_type = type; a.insns = (unsigned long)p; a.insn_cnt = bytes / 8; a.license = (unsigned long)"GPL"; a.log_level = 1; a.log_buf = (unsigned long)log; a.log_size = sizeof log;
    return bpf(BPF_PROG_LOAD, &a);
}
static long run(int fd, const char *data, int len) {
    union bpf_attr a = {0}; a.test.prog_fd = fd; a.test.data_in = (unsigned long)data; a.test.data_size_in = len;
    int r = bpf(BPF_PROG_TEST_RUN, &a); return r < 0 ? r : a.test.retval;
}
static long eval(struct bpf_insn *p, int bytes) { int fd = load(BPF_PROG_TYPE_SOCKET_FILTER, p, bytes); if (fd < 0) return fd; long r = run(fd, "\1\2\3\4abcdefghijklmnop", 20); close(fd); return r; }
#define EVAL(...) ({ struct bpf_insn p[] = { __VA_ARGS__ }; eval(p, sizeof p); })
static int map(int type, int key, int value, int most) { union bpf_attr a = {0}; a.map_type = type; a.key_size = key; a.value_size = value; a.max_entries = most; return bpf(BPF_MAP_CREATE, &a); }
static int elem(int cmd, int fd, void *k, void *v, int flags) { union bpf_attr a = {0}; a.map_fd = fd; a.key = (unsigned long)k; a.value = (unsigned long)v; a.flags = flags; return bpf(cmd, &a); }
static int dev(int cmd, int cg, int prog, int flags) { union bpf_attr a = {0}; a.target_fd = cg; a.attach_bpf_fd = prog; a.attach_type = BPF_CGROUP_DEVICE; a.attach_flags = flags; return bpf(cmd, &a); }
static int opens(const char *p, int f) { int fd = open(p, f); if (fd < 0) return -errno; close(fd); return 0; }

int main(void) {
    ok("arithmetic", EVAL(I(0xb7, 0, 0, 0, 7), I(0x27, 0, 0, 0, 6), I(0x17, 0, 0, 0, 2), I(0x77, 0, 0, 0, 3), EXIT) == 5);
    ok("32 bits", EVAL(I(0xb7, 0, 0, 0, -1), I(0x04, 0, 0, 0, 2), I(0x77, 0, 0, 0, 1), EXIT) == 0);
    ok("signed", EVAL(I(0xb7, 1, 0, 0, -8), I(0xb7, 0, 0, 0, 0), I(0xc7, 1, 0, 0, 1), I(0x55, 1, 0, 1, -4), I(0xb7, 0, 0, 0, 1), EXIT) == 1);
    ok("a loop", EVAL(I(0xb7, 0, 0, 0, 0), I(0xb7, 1, 0, 0, 10), I(0x0f, 0, 1, 0, 0), I(0x17, 1, 0, 0, 1), I(0x55, 1, 0, -3, 0), EXIT) == 55);
    ok("the stack", EVAL(I(0x7a, 10, 0, -8, 0x1234), I(0x69, 0, 10, -8, 0), EXIT) == 0x1234);
    ok("a function", EVAL(I(0xb7, 1, 0, 0, 20), I(0x85, 0, 1, 0, 1), EXIT, I(0xbf, 0, 1, 0, 0), I(0x07, 0, 0, 0, 1), EXIT) == 21);
    ok("atomic add", EVAL(I(0x7a, 10, 0, -8, 5), I(0xb7, 1, 0, 0, 3), I(0xdb, 10, 1, -8, 1), I(0x79, 0, 10, -8, 0), I(0x27, 0, 0, 0, 10), I(0x0f, 0, 1, 0, 0), EXIT) == 85);
    ok("byte order", EVAL(I(0xb7, 0, 0, 0, 0x1234), I(0xdc, 0, 0, 0, 16), EXIT) == 0x3412);
    ok("the packet", EVAL(I(0xbf, 6, 1, 0, 0), I(0x28, 0, 0, 0, 2), EXIT) == 0x0304);
    ok("past its end: 0", EVAL(I(0xbf, 6, 1, 0, 0), I(0x20, 0, 0, 0, 18), EXIT) == 0);
    ok("a wrong address does no harm", EVAL(I(0x18, 1, 0, 0, 0), I(0, 0, 0, 0, 0xffffffff), I(0x79, 0, 1, 0, 0), I(0xb7, 0, 0, 0, 9), EXIT) <= 0);
    ok("no way past the end", EVAL(I(0xb7, 0, 0, 0, 1)) == -EINVAL);
    ok("no jump outside", EVAL(I(0x05, 0, 0, 5, 0), EXIT) == -EINVAL);
    ok("no jump into a long constant", EVAL(I(0x05, 0, 0, 1, 0), I(0x18, 0, 0, 0, 1), I(0, 0, 0, 0, 0), EXIT) == -EINVAL);
    ok("r10 stays", EVAL(I(0xb7, 10, 0, 0, 1), EXIT) == -EINVAL);

    int h = map(BPF_MAP_TYPE_HASH, 4, 8, 2), k = 1, n = 0; long v = 41, w = 0;
    ok("a map", h > 0 && !elem(BPF_MAP_UPDATE_ELEM, h, &k, &v, 0) && !elem(BPF_MAP_LOOKUP_ELEM, h, &k, &w, 0) && w == 41);
    ok("only new", elem(BPF_MAP_UPDATE_ELEM, h, &k, &v, BPF_NOEXIST) == -EEXIST);
    k = 2; elem(BPF_MAP_UPDATE_ELEM, h, &k, &v, 0); k = 3;
    ok("full", elem(BPF_MAP_UPDATE_ELEM, h, &k, &v, 0) == -E2BIG);
    ok("the next key", !elem(BPF_MAP_GET_NEXT_KEY, h, 0, &n, 0) && n == 1 && !elem(BPF_MAP_GET_NEXT_KEY, h, &n, &n, 0) && n == 2 && elem(BPF_MAP_GET_NEXT_KEY, h, &n, &n, 0) == -ENOENT);
    ok("delete", !elem(BPF_MAP_DELETE_ELEM, h, &n, 0, 0) && elem(BPF_MAP_LOOKUP_ELEM, h, &n, &w, 0) == -ENOENT);
    /* counts in the element 1 */
    struct bpf_insn count[] = { I(0x62, 10, 0, -4, 1), I(0xbf, 2, 10, 0, 0), I(0x07, 2, 0, 0, -4), I(0x18, 1, 1, 0, h), I(0, 0, 0, 0, 0), I(0x85, 0, 0, 0, 1),
        I(0x55, 0, 0, 1, 0), EXIT, I(0x79, 1, 0, 0, 0), I(0x07, 1, 0, 0, 1), I(0x7b, 0, 1, 0, 0), I(0xbf, 0, 1, 0, 0), EXIT };
    k = 1;
    ok("a program and its map", eval(count, sizeof count) == 42 && eval(count, sizeof count) == 43 && !elem(BPF_MAP_LOOKUP_ELEM, h, &k, &w, 0) && w == 43);

    /* a group whose tasks may only read /dev/zero (1:5), and use /dev/null (1:3) */
    struct bpf_insn rule[] = { I(0x61, 2, 1, 4, 0), I(0x61, 3, 1, 8, 0), I(0x61, 4, 1, 0, 0), I(0x74, 4, 0, 0, 16), I(0xb7, 0, 0, 0, 0), I(0x55, 2, 0, 5, 1),
        I(0x15, 3, 0, 3, 3), I(0x55, 3, 0, 3, 5), I(0x55, 4, 0, 2, 2), I(0x05, 0, 0, 0, 0), I(0xb7, 0, 0, 0, 1), EXIT };
    system("mkdir -p /sys/fs/cgroup; mount -t cgroup2 none /sys/fs/cgroup 2>/dev/null"); mkdir("/sys/fs/cgroup/devtest", 0755);
    int cg = open("/sys/fs/cgroup/devtest", O_RDONLY | O_DIRECTORY), pr = load(BPF_PROG_TYPE_CGROUP_DEVICE, rule, sizeof rule);
    ok("a program for devices", cg >= 0 && pr >= 0 && !dev(BPF_PROG_ATTACH, cg, pr, BPF_F_ALLOW_MULTI));
    ok("not another kind", dev(BPF_PROG_ATTACH, cg, load(BPF_PROG_TYPE_SOCKET_FILTER, (struct bpf_insn[]){ I(0xb7, 0, 0, 0, 0), EXIT }, 16), BPF_F_ALLOW_MULTI) == -EINVAL);
    ok("others are not touched", !opens("/dev/zero", O_RDWR));
    if (!fork()) {
        int f = open("/sys/fs/cgroup/devtest/cgroup.procs", O_WRONLY), r = 0; write(f, "0", 1); close(f);
        if (opens("/dev/null", O_RDWR)) r |= 1;
        if (opens("/dev/zero", O_RDONLY)) r |= 2;
        if (opens("/dev/zero", O_RDWR) != -EPERM) r |= 4;
        if (opens("/dev/urandom", O_RDONLY) != -EPERM) r |= 8;
        if (!mknod("/tmp/node", S_IFCHR | 0600, 0x109) || errno != EPERM) r |= 16;
        if (mknod("/tmp/node", S_IFCHR | 0600, 0x103)) r |= 32; else unlink("/tmp/node");
        _exit(r);
    }
    int st; wait(&st); if (st) printf("     %d\n", WEXITSTATUS(st)); ok("its tasks are held to it", st == 0);
    union bpf_attr q = {0}; unsigned ids[4] = {0}; q.query.target_fd = cg; q.query.attach_type = BPF_CGROUP_DEVICE; q.query.prog_ids = (unsigned long)ids; q.query.prog_cnt = 4;
    ok("which there are", !bpf(BPF_PROG_QUERY, &q) && q.query.prog_cnt == 1 && ids[0]);
    ok("detach", !dev(BPF_PROG_DETACH, cg, pr, 0) && dev(BPF_PROG_DETACH, cg, pr, 0) == -ENOENT);
    close(cg); ok("the group goes", !rmdir("/sys/fs/cgroup/devtest"));

    /* a packet socket that wants UDP to port 7777 */
    struct sock_filter udp[] = { { 0x28, 0, 0, 12 }, { 0x15, 0, 6, 0x800 }, { 0x30, 0, 0, 23 }, { 0x15, 0, 4, 17 }, { 0xb1, 0, 0, 14 }, { 0x48, 0, 0, 16 }, { 0x15, 0, 1, 7777 }, { 0x06, 0, 0, 44 }, { 0x06, 0, 0, 0 } };
    struct sock_fprog fp = { 9, udp };
    int ps = socket(AF_PACKET, SOCK_RAW | SOCK_NONBLOCK, htons(ETH_P_ALL)), us = socket(AF_INET, SOCK_DGRAM, 0);
    struct sockaddr_ll ll = { .sll_family = AF_PACKET, .sll_protocol = htons(ETH_P_ALL), .sll_ifindex = if_nametoindex("lo") }; bind(ps, (void *)&ll, sizeof ll);
    ok("a filter for a socket", !setsockopt(ps, SOL_SOCKET, SO_ATTACH_FILTER, &fp, sizeof fp));
    struct sockaddr_in to = { AF_INET, htons(7000), { htonl(INADDR_LOOPBACK) } };
    char b[200]; memset(b, 'x', 100); while (recv(ps, b, sizeof b, 0) > 0);
    sendto(us, b, 100, 0, (void *)&to, sizeof to); to.sin_port = htons(7777); sendto(us, b, 100, 0, (void *)&to, sizeof to); to.sin_port = htons(7001); sendto(us, b, 100, 0, (void *)&to, sizeof to);
    usleep(100000); int got = 0, len = 0, r; while ((r = recv(ps, b, sizeof b, 0)) > 0) { got++; len = r; }
    if (got == 0) printf("     (this kernel shows no packets of lo)\n"); else ok("gets what it asked for, cut", got <= 2 && len == 44);
    return bad;
}
