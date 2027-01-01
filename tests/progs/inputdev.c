/* Regression test of the input devices that come and go (kernel/src/drivers/
 * evdev.rs, hiddev.rs): a game controller, a pen and a touch screen made with
 * /dev/uhid, whose reports have to arrive as events, and devices made with
 * /dev/uinput. Run it as root. The uinput part passes on Linux too.
 *   usage: inputdev [watch NAME SECONDS]    (what a device says, as text)
 *          inputdev both                    (press a, b and c on the keyboard: two programs hear all of it,
 *                                            then b, with one of them wanting it alone)
 *          inputdev shake NAME              (both motors for half a second, the weak one, then the program ends) */
#define _GNU_SOURCE
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <linux/input.h>
#include <linux/uhid.h>
#include <linux/uinput.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/stat.h>
#include <sys/sysmacros.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static int bad;
#define ok(c, ...) do { if (!(c)) { bad++; printf("FAILED %d: %s: ", __LINE__, #c); printf(__VA_ARGS__); printf(" (errno %d)\n", errno); } } while (0)
#define BIT(a, b) ((a)[(b) / 8] >> ((b) % 8) & 1)

/* the event file of the device with this name, opened */
static int find(const char *name, char *path)
{
	for (int t = 0; t < 40; t++) {
		DIR *d = opendir("/dev/input");
		struct dirent *e;
		while (d && (e = readdir(d))) {
			char n[256] = "", p[300];
			if (strncmp(e->d_name, "event", 5)) continue;
			snprintf(p, sizeof p, "/dev/input/%s", e->d_name);
			int fd = open(p, O_RDWR | O_NONBLOCK);
			if (fd < 0) continue;
			ioctl(fd, EVIOCGNAME(sizeof n), n);
			if (!strcmp(n, name)) { closedir(d); strcpy(path, p); return fd; }
			close(fd);
		}
		if (d) closedir(d);
		usleep(50000);
	}
	return -1;
}

/* the events that are there, as text: "3:0=5 1:304=1 |" (| is SYN_REPORT) */
static char *events(int fd)
{
	static char out[4096];
	struct input_event e[64];
	size_t o = 0;
	ssize_t n;
	struct pollfd p = { fd, POLLIN, 0 };
	poll(&p, 1, 500);
	out[0] = 0;
	while ((n = read(fd, e, sizeof e)) > 0)
		for (size_t i = 0; i < n / sizeof *e; i++)
			o += e[i].type == EV_SYN && !e[i].code ? sprintf(out + o, "|") : sprintf(out + o, "%d:%d=%d ", e[i].type, e[i].code, e[i].value);
	return out;
}
static void want(int line, int fd, const char *w)
{
	char *g = events(fd);
	if (strcmp(g, w)) { bad++; printf("FAILED %d: wanted \"%s\"\n             got \"%s\"\n", line, w, g); }
}
#define WANT(fd, w) want(__LINE__, fd, w)

static int hid_(const char *name, const unsigned char *rd, size_t n, int bus, int vendor, int product)
{
	struct uhid_event e = { .type = UHID_CREATE2 };
	int fd = open("/dev/uhid", O_RDWR);
	ok(fd >= 0, "/dev/uhid");
	strcpy((char *)e.u.create2.name, name);
	memcpy(e.u.create2.rd_data, rd, n);
	e.u.create2.rd_size = n; e.u.create2.bus = bus; e.u.create2.vendor = vendor; e.u.create2.product = product; e.u.create2.version = 0x111;
	ok(write(fd, &e, sizeof e) > 0, "create");
	return fd;
}
static int hid(const char *name, const unsigned char *rd, size_t n, int product) { return hid_(name, rd, n, BUS_BLUETOOTH, 0x1209, product); }
static void send_(int fd, const unsigned char *r, size_t n)
{
	struct uhid_event e = { .type = UHID_INPUT2 };
	e.u.input2.size = n; memcpy(e.u.input2.data, r, n);
	ok(write(fd, &e, sizeof e) > 0, "report");
}
#define REPORT(fd, ...) do { const unsigned char r_[] = { __VA_ARGS__ }; send_(fd, r_, sizeof r_); } while (0)

/* Two sticks and two triggers (8 bits), a hat, 13 buttons: like Sony's */
static const unsigned char pad_rd[] = {
	0x05, 1, 0x09, 5, 0xA1, 1, 0x85, 1,
	0x09, 0x30, 0x09, 0x31, 0x09, 0x32, 0x09, 0x35, 0x15, 0, 0x26, 0xFF, 0, 0x75, 8, 0x95, 4, 0x81, 2,
	0x09, 0x39, 0x15, 0, 0x25, 7, 0x35, 0, 0x46, 0x3B, 1, 0x65, 0x14, 0x75, 4, 0x95, 1, 0x81, 0x42, 0x65, 0,
	0x05, 9, 0x19, 1, 0x29, 13, 0x15, 0, 0x25, 1, 0x75, 1, 0x95, 13, 0x81, 2, 0x95, 7, 0x81, 1,
	0x05, 1, 0x09, 0x33, 0x09, 0x34, 0x26, 0xFF, 0, 0x75, 8, 0x95, 2, 0x81, 2, 0xC0 };
/* A pen on a screen: tip, barrel, eraser, in range; X, Y, pressure, tilt */
static const unsigned char pen_rd[] = {
	0x05, 0x0D, 0x09, 2, 0xA1, 1, 0x85, 7, 0x09, 0x20, 0xA1, 0,
	0x09, 0x42, 0x09, 0x44, 0x09, 0x45, 0x09, 0x3C, 0x09, 0x32, 0x15, 0, 0x25, 1, 0x75, 1, 0x95, 5, 0x81, 2, 0x95, 3, 0x81, 3,
	0x05, 1, 0x09, 0x30, 0x26, 0x10, 0x27, 0x35, 0, 0x46, 0xE8, 3, 0x55, 0x0E, 0x65, 0x11, 0x75, 16, 0x95, 1, 0x81, 2,
	0x09, 0x31, 0x26, 0x88, 0x13, 0x46, 0xF4, 1, 0x81, 2,
	0x05, 0x0D, 0x09, 0x30, 0x26, 0xFF, 0x0F, 0x45, 0, 0x65, 0, 0x55, 0, 0x81, 2,
	0x09, 0x3D, 0x09, 0x3E, 0x15, 0xA6, 0x25, 0x5A, 0x75, 8, 0x95, 2, 0x81, 2, 0xC0, 0xC0 };
/* A touch screen: two fingers in a report, and how many there are */
#define FINGER 0x05, 0x0D, 0x09, 0x22, 0xA1, 2, 0x09, 0x42, 0x15, 0, 0x25, 1, 0x75, 1, 0x95, 1, 0x81, 2, 0x95, 7, 0x81, 3, \
	0x09, 0x51, 0x25, 0x7F, 0x75, 8, 0x95, 1, 0x81, 2, 0x05, 1, 0x09, 0x30, 0x26, 0xFF, 0x0F, 0x75, 16, 0x81, 2, 0x09, 0x31, 0x81, 2, 0xC0
static const unsigned char touch_rd[] = { 0x05, 0x0D, 0x09, 4, 0xA1, 1, 0x85, 3, FINGER, FINGER,
	0x05, 0x0D, 0x09, 0x54, 0x25, 0x0A, 0x75, 8, 0x95, 1, 0x81, 2, 0xC0 };

static void controllers(void)
{
	char p[300]; unsigned char b[96] = { 0 }; struct input_id id; struct input_absinfo a; struct stat st;
	int u = hid("Test Pad", pad_rd, sizeof pad_rd, 1), f = find("Test Pad", p);
	ok(f >= 0, "no event file for the controller"); if (f < 0) return;
	ok(!ioctl(f, EVIOCGID, &id) && id.bustype == 5 && id.vendor == 0x1209 && id.product == 1 && id.version == 0x111, "id");
	ok(ioctl(f, EVIOCGBIT(EV_KEY, sizeof b), b) > 0 && BIT(b, BTN_SOUTH) && BIT(b, BTN_THUMBL - 1) && !BIT(b, BTN_THUMBL) && !BIT(b, BTN_TRIGGER), "buttons");
	memset(b, 0, sizeof b);
	ok(ioctl(f, EVIOCGBIT(EV_ABS, 8), b) == 8 && b[0] == 0x3F && b[2] == 3 && !b[1], "axes %02x %02x %02x", b[0], b[1], b[2]);
	ok(!ioctl(f, EVIOCGABS(ABS_X), &a) && a.minimum == 0 && a.maximum == 255 && a.value == 128 && a.flat == 15, "X: %d..%d at %d flat %d", a.minimum, a.maximum, a.value, a.flat);
	ok(!ioctl(f, EVIOCGABS(ABS_HAT0X), &a) && a.minimum == -1 && a.maximum == 1, "hat");
	ok(!fstat(f, &st) && S_ISCHR(st.st_mode) && major(st.st_rdev) == 13 && minor(st.st_rdev) == 64 + atoi(p + 16), "rdev %d:%d of %s", major(st.st_rdev), minor(st.st_rdev), p);
	events(f);
	/* rest; then X, the hat up and right, the first button; then all back */
	REPORT(u, 1, 128, 128, 128, 128, 8, 0, 0, 0, 0);
	WANT(f, "3:2=128 3:5=128 |");
	REPORT(u, 1, 255, 128, 128, 128, 0x11, 0, 0, 0, 200);
	WANT(f, "3:0=255 3:16=1 3:17=-1 1:304=1 3:4=200 |");
	REPORT(u, 1, 128, 128, 128, 128, 0x06, 0, 1, 0, 0);
	WANT(f, "3:0=128 3:16=-1 3:17=0 1:304=0 1:316=1 3:4=0 |");
	/* two who read: each gets everything; one alone after EVIOCGRAB */
	int g = open(p, O_RDONLY | O_NONBLOCK);
	REPORT(u, 1, 128, 128, 128, 128, 8, 0, 0, 0, 0);
	WANT(f, "3:16=0 1:316=0 |"); WANT(g, "3:16=0 1:316=0 |");
	ok(!ioctl(g, EVIOCGRAB, 1) && ioctl(f, EVIOCGRAB, 1) < 0 && errno == EBUSY, "grab");
	REPORT(u, 1, 0, 128, 128, 128, 8, 0, 0, 0, 0);
	WANT(f, ""); WANT(g, "3:0=0 |");
	close(g);
	REPORT(u, 1, 128, 128, 128, 128, 8, 0, 0, 0, 0);
	WANT(f, "3:0=128 |");
	/* unplugged */
	close(u);
	struct pollfd q = { f, POLLIN, 0 }; char c[24];
	ok(poll(&q, 1, 1000) == 1 && q.revents & POLLHUP, "poll %x", q.revents);
	ok(read(f, c, 24) < 0 && errno == ENODEV, "read after it has gone");
	ok(access(p, F_OK) && errno == ENOENT, "%s is still there", p);
	close(f);
}

static void pens(void)
{
	char p[300]; struct input_absinfo a; unsigned char b[8] = { 0 };
	int u = hid("Test Screen", pen_rd, sizeof pen_rd, 2), f = find("Test Screen Pen", p);
	ok(f >= 0, "no event file for the pen"); if (f < 0) return;
	ok(!ioctl(f, EVIOCGABS(ABS_X), &a) && a.maximum == 10000 && a.resolution == 100, "X to %d, %d per mm", a.maximum, a.resolution);
	ok(!ioctl(f, EVIOCGABS(ABS_TILT_X), &a) && a.minimum == -90 && a.maximum == 90, "tilt %d..%d", a.minimum, a.maximum);
	ok(ioctl(f, EVIOCGPROP(8), b) > 0 && BIT(b, INPUT_PROP_DIRECT), "properties");
	REPORT(u, 7, 0x10, 0xE8, 3, 0xD0, 7, 0, 0, 10, 0xF6);
	WANT(f, "3:0=1000 3:1=2000 3:26=10 3:27=-10 1:320=1 |");
	REPORT(u, 7, 0x13, 0xE8, 3, 0xD0, 7, 0, 1, 10, 0xF6);
	WANT(f, "3:24=256 1:330=1 1:331=1 |");
	REPORT(u, 7, 0, 0, 0, 0, 0, 0, 0, 0, 0);
	WANT(f, "1:330=0 1:331=0 1:320=0 |");
	REPORT(u, 7, 0x1C, 0xE8, 3, 0xD0, 7, 5, 0, 10, 0xF6); /* turned round, on the screen */
	WANT(f, "3:24=5 1:330=1 1:321=1 |");
	close(u); close(f);
}

static void screens(void)
{
	char p[300]; int s[11] = { ABS_MT_TRACKING_ID };
	int u = hid("Test Touch", touch_rd, sizeof touch_rd, 3), f = find("Test Touch", p);
	ok(f >= 0, "no event file for the touch screen"); if (f < 0) return;
	REPORT(u, 3, 1, 5, 100, 0, 200, 0, 0, 0, 0, 0, 0, 0, 1);
	WANT(f, "3:57=1 3:53=100 3:54=200 3:0=100 3:1=200 1:330=1 |");
	REPORT(u, 3, 1, 5, 101, 0, 200, 0, 1, 6, 0, 1, 0, 2, 2);
	WANT(f, "3:53=101 3:47=1 3:57=2 3:53=256 3:54=512 3:0=101 |");
	ok(!ioctl(f, EVIOCGMTSLOTS(sizeof s), s) && s[1] == 1 && s[2] == 2 && s[3] == -1, "slots %d %d %d", s[1], s[2], s[3]);
	/* the first finger goes; a frame of three fingers in two reports */
	REPORT(u, 3, 0, 5, 101, 0, 200, 0, 1, 6, 0, 1, 0, 2, 2);
	WANT(f, "3:47=0 3:57=-1 3:0=256 3:1=512 |");
	REPORT(u, 3, 1, 6, 0, 1, 0, 2, 1, 7, 9, 0, 9, 0, 3);
	WANT(f, "");
	REPORT(u, 3, 1, 8, 10, 0, 10, 0, 0, 0, 0, 0, 0, 0, 0);
	WANT(f, "3:57=3 3:53=9 3:54=9 3:47=2 3:57=4 3:53=10 3:54=10 3:0=9 3:1=9 |");
	REPORT(u, 3, 0, 6, 0, 1, 0, 2, 0, 7, 9, 0, 9, 0, 2);
	WANT(f, "3:47=0 3:57=-1 3:47=1 3:57=-1 3:47=2 3:57=-1 1:330=0 |");
	close(u); close(f);
}

static void made(void)
{
	struct uinput_setup s = { .id = { BUS_USB, 0x45e, 0x28e, 0x110 }, .name = "Made Pad" };
	struct uinput_abs_setup a = { .code = ABS_X, .absinfo = { .minimum = -32768, .maximum = 32767, .flat = 128 } };
	char p[300], n[64] = "", q[400]; struct input_absinfo g;
	int u = open("/dev/uinput", O_RDWR | O_NONBLOCK);
	ok(u >= 0, "/dev/uinput"); if (u < 0) return;
	ok(!ioctl(u, UI_SET_EVBIT, EV_KEY) && !ioctl(u, UI_SET_KEYBIT, BTN_SOUTH) && !ioctl(u, UI_SET_KEYBIT, BTN_MODE) && !ioctl(u, UI_SET_EVBIT, EV_ABS), "bits");
	ok(!ioctl(u, UI_ABS_SETUP, &a) && !ioctl(u, UI_DEV_SETUP, &s) && !ioctl(u, UI_DEV_CREATE), "create");
	ok(ioctl(u, UI_GET_SYSNAME(sizeof n), n) > 0 && !strncmp(n, "input", 5), "name %s", n);
	int f = find("Made Pad", p);
	ok(f >= 0, "no event file"); if (f < 0) return;
	snprintf(q, sizeof q, "/sys/devices/virtual/input/%s/capabilities/abs", n);
	int c = open(q, O_RDONLY); char t[8] = ""; ok(c >= 0 && read(c, t, 7) > 0 && atoi(t) == 1, "%s: %s", q, t); close(c);
	ok(!ioctl(f, EVIOCGABS(ABS_X), &g) && g.minimum == -32768 && g.maximum == 32767 && g.flat == 128, "axis");
	struct input_event e[] = { { .type = EV_KEY, .code = BTN_SOUTH, .value = 1 }, { .type = EV_ABS, .code = ABS_X, .value = -5 }, { .type = EV_KEY, .code = BTN_NORTH, .value = 1 }, { .type = EV_SYN } };
	ok(write(u, e, sizeof e) == sizeof e, "events");
	WANT(f, "1:304=1 3:0=-5 |");
	unsigned char k[96] = { 0 };
	ok(ioctl(f, EVIOCGKEY(sizeof k), k) > 0 && BIT(k, BTN_SOUTH) && !BIT(k, BTN_MODE), "keys down");
	ok(!ioctl(u, UI_DEV_DESTROY), "destroy");
	char x[24]; ok(read(f, x, 24) < 0 && errno == ENODEV, "after it");
	close(f); close(u);
	/* the older way, a keyboard with a lamp */
	struct uinput_user_dev o = { .name = "Made Keys", .id = { BUS_USB, 1, 2, 3 } };
	u = open("/dev/uinput", O_RDWR | O_NONBLOCK);
	ioctl(u, UI_SET_EVBIT, EV_KEY); ioctl(u, UI_SET_EVBIT, EV_LED); ioctl(u, UI_SET_LEDBIT, LED_CAPSL);
	for (int i = 1; i < 100; i++) ioctl(u, UI_SET_KEYBIT, i);
	ok(write(u, &o, sizeof o) == sizeof o && !ioctl(u, UI_DEV_CREATE), "the older way");
	f = find("Made Keys", p); ok(f >= 0, "no event file"); if (f < 0) return;
	struct input_event l[] = { { .type = EV_LED, .code = LED_CAPSL, .value = 1 }, { .type = EV_SYN } };
	ok(write(f, l, sizeof l) == sizeof l && read(u, e, sizeof *e) == sizeof *e && e[0].type == EV_LED && e[0].value == 1, "the lamp");
	close(u); close(f);
}

/* ---- force feedback */
static double now(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec * 1e3 + t.tv_nsec / 1e6; }
static struct ff_effect rumble(int strong, int weak, int ms)
{
	struct ff_effect e = { .type = FF_RUMBLE, .id = -1, .replay.length = ms, .u.rumble = { strong, weak } };
	return e;
}
static int play(int f, int code, int value) { struct input_event e = { .type = EV_FF, .code = code, .value = value }; return write(f, &e, sizeof e); }

/* the next report for the motors: strong * 256 + weak, or -1 when none comes */
static int motors(int u, int ms)
{
	static struct uhid_event e;
	for (double end = now() + ms; now() < end;) {
		struct pollfd p = { u, POLLIN, 0 };
		poll(&p, 1, end - now() + 1);
		if (read(u, &e, sizeof e) <= 0 || e.type != UHID_OUTPUT) continue;
		ok(e.u.output.size == 32 && e.u.output.rtype == UHID_OUTPUT_REPORT && e.u.output.data[0] == 5 && e.u.output.data[1] == 1, "report %d of %d bytes", e.u.output.data[0], e.u.output.size);
		return e.u.output.data[5] << 8 | e.u.output.data[4];
	}
	return -1;
}
#define MOTORS(u, w) do { int g_ = motors(u, 1000); ok(g_ == (w), "motors %x, not %x", g_, w); } while (0)
static void shaking(void)
{
	char p[300]; unsigned char b[16] = { 0 }; int n = 0;
	int u = hid_("Sony Pad", pad_rd, sizeof pad_rd, BUS_USB, 0x54C, 0x5C4), f = find("Sony Pad", p);
	ok(f >= 0, "no event file"); if (f < 0) return;
	fcntl(u, F_SETFL, O_NONBLOCK);
	ok(ioctl(f, EVIOCGBIT(EV_FF, sizeof b), b) > 0 && BIT(b, FF_RUMBLE) && BIT(b, FF_PERIODIC) && BIT(b, FF_SINE) && BIT(b, FF_GAIN) && !BIT(b, FF_CONSTANT), "what it can do");
	ok(ioctl(f, EVIOCGBIT(0, sizeof b), b) > 0 && BIT(b, EV_FF), "that it can");
	ok(!ioctl(f, EVIOCGEFFECTS, &n) && n == 16, "%d effects", n);
	/* played, and over by itself */
	struct ff_effect e = rumble(0xC000, 0x4000, 300);
	ok(!ioctl(f, EVIOCSFF, &e) && e.id == 0, "effect %d", e.id);
	ok(motors(u, 100) == -1, "it is not played yet");
	double t = now();
	ok(play(f, e.id, 1) == sizeof(struct input_event), "play");
	MOTORS(u, 0xC040); MOTORS(u, 0);
	ok(now() - t > 250 && now() - t < 450, "for %.0f ms", now() - t);
	/* two at a time, one changed while it is played, half as strong, stopped */
	struct ff_effect g = rumble(0x3000, 0x1000, 0);
	ok(!ioctl(f, EVIOCSFF, &g) && g.id == 1, "effect %d", g.id);
	play(f, 1, 1); MOTORS(u, 0x3010);
	play(f, 0, 1); MOTORS(u, 0xF050); MOTORS(u, 0x3010);
	g.u.rumble.strong_magnitude = 0x8000; ok(!ioctl(f, EVIOCSFF, &g) && g.id == 1, "changed");
	MOTORS(u, 0x8010);
	play(f, FF_GAIN, 0x8000); MOTORS(u, 0x4008);
	play(f, FF_GAIN, 0xFFFF); MOTORS(u, 0x8010);
	play(f, 1, 0); MOTORS(u, 0);
	/* twice, with a pause before each */
	e.replay.delay = 100; e.replay.length = 100; ioctl(f, EVIOCSFF, &e);
	t = now(); play(f, 0, 2); MOTORS(u, 0xC040); MOTORS(u, 0); MOTORS(u, 0xC040); MOTORS(u, 0);
	ok(now() - t > 350 && now() - t < 600, "twice in %.0f ms", now() - t);
	/* a wave that swells */
	struct ff_effect s = { .type = FF_PERIODIC, .id = -1, .replay.length = 400, .u.periodic = { .waveform = FF_SINE, .period = 50, .magnitude = -0x7FFF, .envelope = { .attack_length = 200, .attack_level = 0 } } };
	ok(!ioctl(f, EVIOCSFF, &s) && s.id == 2, "wave %d", s.id);
	play(f, 2, 1);
	int last = -1, steps = 0; for (int v; (v = motors(u, 1000)) > 0; last = v, steps++) ok(v > last, "%x after %x", v, last);
	ok(steps > 2 && steps < 12 && last >= 0xFEFE, "%d steps to %x", steps, last);
	/* what is refused */
	struct ff_effect x = s; x.u.periodic.waveform = FF_SAW_UP; ok(ioctl(f, EVIOCSFF, &x) < 0 && errno == EINVAL, "a wave it does not have");
	x = s; x.id = 0; ok(ioctl(f, EVIOCSFF, &x) < 0 && errno == EINVAL, "another kind in its place");
	x = e; x.id = 9; ok(ioctl(f, EVIOCSFF, &x) < 0 && errno == EINVAL, "a number that is not there");
	x = e; x.id = -7; ok(ioctl(f, EVIOCSFF, &x) < 0 && errno == EINVAL, "a number below 0");
	x = e; x.type = 0xFFFF; ok(ioctl(f, EVIOCSFF, &x) < 0 && errno == EINVAL, "a kind that is none");
	ok(ioctl(f, EVIOCSFF, 0) < 0 && errno == EFAULT, "no address");
	play(f, 15, 1); play(f, 0x5F, 1); play(f, 0xFFFF, 1); play(f, FF_GAIN, -1); play(f, FF_AUTOCENTER, 5);
	ok(motors(u, 100) == -1, "events about nothing");
	/* another program: its own effects, and no others; they go with it */
	int o = open(p, O_RDWR);
	x = e; ok(ioctl(o, EVIOCSFF, &x) < 0 && errno == EACCES, "an effect of somebody else is changed");
	ok(ioctl(o, EVIOCRMFF, 0) < 0 && errno == EACCES, "or removed");
	x = rumble(0x2000, 0x2000, 0); ok(!ioctl(o, EVIOCSFF, &x) && x.id == 3, "effect %d", x.id);
	play(o, 3, 1); MOTORS(u, 0x2020);
	close(o); MOTORS(u, 0);
	ok(!ioctl(f, EVIOCRMFF, 1) && ioctl(f, EVIOCRMFF, 1) < 0 && errno == EINVAL && ioctl(f, EVIOCRMFF, -1) < 0 && ioctl(f, EVIOCRMFF, 1000) < 0, "removed once");
	for (n = 0; n < 20; n++) { x = rumble(1, 1, 1); if (ioctl(f, EVIOCSFF, &x)) break; }
	ok(n == 14 && errno == ENOSPC, "%d more", n);
	/* the controller goes while it shakes */
	play(f, 0, 100); close(u); usleep(300000);
	ok(play(f, 0, 1) < 0 && errno == ENODEV && ioctl(f, EVIOCSFF, &e) < 0 && errno == ENODEV, "after it");
	close(f);
	/* one of which nothing is known has no motors */
	u = hid("Plain Pad", pad_rd, sizeof pad_rd, 1); f = find("Plain Pad", p);
	ok(ioctl(f, EVIOCSFF, &e) < 0 && errno == ENOSYS && play(f, 0, 1) > 0, "motors of a pad without");
	close(u); close(f);
}
/* a device whose effects a program plays (Steam) */
static void played(void)
{
	struct uinput_setup s = { .id = { BUS_USB, 0x28DE, 0x11FF, 1 }, .name = "Made Shaker" };
	char p[300]; int st, u = open("/dev/uinput", O_RDWR);
	ok(!ioctl(u, UI_SET_EVBIT, EV_KEY) && !ioctl(u, UI_SET_KEYBIT, BTN_SOUTH) && !ioctl(u, UI_SET_EVBIT, EV_FF) && !ioctl(u, UI_SET_FFBIT, FF_RUMBLE) && !ioctl(u, UI_SET_FFBIT, FF_GAIN), "bits");
	ok(ioctl(u, UI_SET_FFBIT, 0x80) < 0 && errno == EINVAL, "a kind that is none");
	ok(!ioctl(u, UI_DEV_SETUP, &s) && ioctl(u, UI_DEV_CREATE) < 0 && errno == EINVAL, "effects, but none at a time");
	s.ff_effects_max = 4;
	ok(!ioctl(u, UI_DEV_SETUP, &s) && !ioctl(u, UI_DEV_CREATE), "create");
	int f = find("Made Shaker", p);
	ok(f >= 0, "no event file"); if (f < 0) return;
	pid_t c = fork();
	if (!c) { /* it takes the first and its change, refuses the second, hears of all else, and goes with a question open */
		static const char *said[] = { "upload 0 1000 old 0", "play 0 3", "upload 0 2000 old 1000", "upload 1 3000 old 0", "play 96 100", "erase 0", "upload 0 4000 old 0" };
		close(f); alarm(10); bad = 0;
		for (unsigned i = 0; i < sizeof said / sizeof *said; i++) {
			struct input_event e; char t[64] = "?";
			if (read(u, &e, sizeof e) != sizeof e) _exit(1);
			if (e.type == EV_UINPUT && e.code == UI_FF_UPLOAD) {
				struct uinput_ff_upload q = { .request_id = e.value };
				ok(!ioctl(u, UI_BEGIN_FF_UPLOAD, &q), "begin");
				sprintf(t, "upload %d %x old %x", q.effect.id, q.effect.u.rumble.strong_magnitude, q.old.u.rumble.strong_magnitude);
				if (i == 6) { ok(!strcmp(t, said[i]), "%s, not %s", t, said[i]); ioctl(u, UI_DEV_DESTROY); break; }
				q.retval = q.effect.id == 1 ? -ENOSPC : 0;
				ok(!ioctl(u, UI_END_FF_UPLOAD, &q) && ioctl(u, UI_END_FF_UPLOAD, &q) < 0 && errno == EINVAL, "end, once");
			} else if (e.type == EV_UINPUT && e.code == UI_FF_ERASE) {
				struct uinput_ff_erase q = { .request_id = e.value };
				ok(ioctl(u, UI_BEGIN_FF_UPLOAD, &(struct uinput_ff_upload) { .request_id = e.value }) < 0, "another kind of question");
				ok(!ioctl(u, UI_BEGIN_FF_ERASE, &q) && !ioctl(u, UI_END_FF_ERASE, &q) && ioctl(u, UI_BEGIN_FF_ERASE, &q) < 0, "erase");
				sprintf(t, "erase %d", q.effect_id);
			} else if (e.type == EV_FF) sprintf(t, "play %d %d", e.code, e.value);
			ok(!strcmp(t, said[i]), "%s, not %s", t, said[i]);
		}
		_exit(bad);
	}
	close(u);
	struct ff_effect e = rumble(0x1000, 0, 100), g = rumble(0x3000, 0, 100);
	ok(!ioctl(f, EVIOCSFF, &e) && e.id == 0, "first");
	play(f, 0, 3); play(f, 3, 1);
	e.u.rumble.strong_magnitude = 0x2000; ok(!ioctl(f, EVIOCSFF, &e), "changed");
	ok(ioctl(f, EVIOCSFF, &g) < 0 && errno == ENOSPC, "refused by the program");
	play(f, FF_GAIN, 100);
	ok(!ioctl(f, EVIOCRMFF, 0), "remove");
	g.u.rumble.strong_magnitude = 0x4000; g.id = -1;
	double t = now(); ok(ioctl(f, EVIOCSFF, &g) < 0 && errno == ENODEV && now() - t < 1500, "the program ends instead of an answer (%.0f ms)", now() - t);
	ok(waitpid(c, &st, 0) == c && !st, "the program behind it: %x", st);
	close(f);
}
static int shake(const char *name)
{
	char p[300]; int f = -1;
	for (int i = 0; i < 10 && f < 0; i++) f = find(name, p);
	struct ff_effect e = rumble(0xFFFF, 0x8000, 500), g = rumble(0, 0x4000, 0);
	if (f < 0 || ioctl(f, EVIOCSFF, &e) || play(f, e.id, 1) < 0) { printf("shake: %s: %s\n", name, strerror(errno)); return 1; }
	usleep(800000);
	ioctl(f, EVIOCSFF, &g); play(f, g.id, 1); usleep(300000);
	printf("shake: %s has shaken\n", name);
	return 0;
}

static int watch(const char *name, int seconds)
{
	char p[300]; int f = -1;
	for (int i = 0; i < seconds * 2; i++) {
		if (f < 0) { f = find(name, p); if (f >= 0) printf("%s is %s\n", name, p); }
		if (f < 0) continue;
		char *e = events(f);
		if (*e) printf("%s\n", e);
		struct pollfd q = { f, POLLIN, 0 };
		if (poll(&q, 1, 0) == 1 && q.revents & POLLHUP) { printf("%s has gone\n", p); close(f); f = -1; }
	}
	return 0;
}

/* Whoever opens a device hears everything that it says: the session manager listens to the same keyboard
 * as the desktop. One may ask to be the only one. */
static void keys(int fd, int n, char *out)
{
	struct input_event e;
	struct pollfd p = { fd, POLLIN, 0 };
	*out = 0;
	while (n && poll(&p, 1, 20000) > 0)
		while (n && read(fd, &e, sizeof e) == sizeof e)
			if (e.type == EV_KEY && e.value != 2) { out += sprintf(out, "%d=%d ", e.code, e.value); n--; }
	usleep(50000);
	while (read(fd, &e, sizeof e) > 0);	/* the end of the last report */
}
static int both(void)
{
	char a[256], b[256], path[300], *all = "30=1 30=0 48=1 48=0 46=1 46=0 ";
	int x = find("AT Translated Set 2 keyboard", path), y = open(path, O_RDONLY | O_NONBLOCK), z;
	ok(x >= 0 && y >= 0, "the keyboard");
	printf("KEYS-NOW\n"); fflush(stdout);
	keys(x, 6, a); keys(y, 6, b);
	ok(!strcmp(a, all), "the first hears %s", a);
	ok(!strcmp(b, all), "the second hears %s", b);
	ok(!ioctl(x, EVIOCGRAB, 1), "it may be had alone");
	ok(ioctl(y, EVIOCGRAB, 1) < 0 && errno == EBUSY, "by one");
	ok(ioctl(y, EVIOCGRAB, 0) < 0 && errno == EINVAL, "who may give it back");
	printf("KEYS-ALONE\n"); fflush(stdout);
	keys(x, 2, a);
	ok(!strcmp(a, "48=1 48=0 "), "the one hears %s", a);
	ok(read(y, b, sizeof b) < 0 && errno == EAGAIN, "the other nothing");
	close(x);
	ok(!ioctl(y, EVIOCGRAB, 1) && !ioctl(y, EVIOCGRAB, 0), "a closed file lets go");
	z = open(path, O_RDONLY | O_NONBLOCK);
	ok(read(z, b, sizeof b) < 0 && errno == EAGAIN, "what was before is not heard");
	printf("BOTH-%s\n", bad ? "BAD" : "OK");
	return !!bad;
}

int main(int argc, char **argv)
{
	if (argc == 2 && !strcmp(argv[1], "both")) return both();
	if (argc == 4 && !strcmp(argv[1], "watch")) return watch(argv[2], atoi(argv[3]));
	if (argc == 3 && !strcmp(argv[1], "shake")) return shake(argv[2]);
	controllers(); pens(); screens(); made(); shaking(); played();
	printf("inputdev: %s\n", bad ? "FAILED" : "all ok");
	return !!bad;
}
