/* NVIDIA's driver from a program, as its libraries use it: the control
 * device, the list of GPUs, the resource manager's objects, a GPU's file.
 *   nvtest VERSION
 * Exit status 0 when the driver answers (the GPU itself may fail to start). */
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <sys/sysmacros.h>
#include <unistd.h>

struct ver { uint32_t cmd, reply; char s[64]; };
struct card { uint8_t valid; uint8_t pad[3]; uint32_t domain; uint8_t bus, slot, fn, pad1; uint16_t vendor, device; uint32_t gpu_id; uint16_t irq; uint16_t pad2;
	uint64_t reg, regsz, fb, fbsz; uint32_t minor; uint8_t name[10]; uint8_t pad4[2]; };
struct alloc { uint32_t root, parent, object, class; uint64_t params; uint32_t size, status; };
struct control { uint32_t client, object, cmd, flags; uint64_t params; uint32_t size, status; };
struct wait { int32_t rc; uint32_t status; };
#define CMD(n, t) _IOWR('F', n, t)

int
main(int argc, char **argv)
{
	int ctl = open("/dev/nvidiactl", O_RDWR | O_CLOEXEC), g, r, bad = 0;
	struct ver v = { 0 };
	struct card c[32];
	struct stat st;

	if (ctl < 0) { perror("/dev/nvidiactl"); return 1; }
	fstat(ctl, &st);
	printf("nvidiactl: %u:%u\n", major(st.st_rdev), minor(st.st_rdev));
	bad |= major(st.st_rdev) != 195 || minor(st.st_rdev) != 255;
	strcpy(v.s, argc > 1 ? argv[1] : "1.2");
	r = ioctl(ctl, CMD(210, struct ver), &v);
	printf("version check: %d, reply %u, %s\n", r, v.reply, v.s);
	bad |= r != 0;
	memset(c, 0, sizeof(c));
	printf("card struct %zu\n", sizeof(c[0]));
	r = ioctl(ctl, CMD(200, struct card[32]), c);
	printf("cards: %d (%s): %04x:%04x at %02x:%02x id %#x regs %#llx fb %#llx + %llu MiB minor %u\n", r, strerror(errno), c[0].vendor, c[0].device, c[0].bus, c[0].slot, c[0].gpu_id,
	    (unsigned long long)c[0].reg, (unsigned long long)c[0].fb, (unsigned long long)c[0].fbsz >> 20, c[0].minor);
	bad |= r != 0 || !c[0].valid;
	/* NV01_ROOT_CLIENT, and NV0000_CTRL_CMD_GPU_GET_ATTACHED_IDS */
	struct alloc a = { 0, 0, 0, 0x41, 0, 0, 0 };
	r = ioctl(ctl, CMD(0x2b, struct alloc), &a);
	printf("client: %d, handle %#x status %#x\n", r, a.object, a.status);
	bad |= r != 0 || a.status != 0;
	uint32_t ids[32];
	memset(ids, 0xff, sizeof(ids));
	struct control q = { a.object, a.object, 0x201, 0, (uint64_t)(uintptr_t)ids, sizeof(ids), 0 };
	r = ioctl(ctl, CMD(0x2a, struct control), &q);
	printf("attached GPUs: %d, status %#x, first %#x\n", r, q.status, ids[0]);
	bad |= r != 0 || q.status != 0;
	uint32_t probed[64];
	memset(probed, 0xff, sizeof(probed));
	q.cmd = 0x214; q.params = (uint64_t)(uintptr_t)probed; q.size = sizeof(probed);
	r = ioctl(ctl, CMD(0x2a, struct control), &q);
	printf("probed GPUs: %d, status %#x, first %#x\n", r, q.status, probed[0]);
	struct pollfd p = { ctl, POLLIN, 0 };
	printf("poll: %d\n", poll(&p, 1, 10));
	r = mmap(NULL, 4096, PROT_READ, MAP_SHARED, ctl, 0) == MAP_FAILED;
	printf("mmap of nothing refused: %d\n", r);
	bad |= !r;
	g = open("/dev/nvidia0", O_RDWR | O_CLOEXEC | O_NONBLOCK);
	printf("nvidia0: %d (%s)\n", g, g < 0 ? strerror(errno) : "open");
	if (g >= 0) {
		struct wait w = { 0 };
		r = ioctl(g, CMD(218, struct wait), &w);
		printf("start: %d, rc %d, status %#x\n", r, w.rc, w.status);
		close(g);
	}
	int m = open("/dev/nvidia-modeset", O_RDWR);
	printf("nvidia-modeset: %d (%s)\n", m, m < 0 ? strerror(errno) : "open");
	bad |= m < 0;
	close(m);
	close(ctl);
	printf(bad ? "FAILED\n" : "ok\n");
	return bad;
}
