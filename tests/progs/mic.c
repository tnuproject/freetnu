/* Record from the capture device and check what comes out, for the simulated
 * microphones of tests/qemu/devices/dev-testsof.c: 440 Hz left, 880 Hz right.
 *   mic            record, pause, record again, overrun, two users, mmap
 *   mic quick      one recording (for the fault injection runs) */
#include <errno.h>
#include <fcntl.h>
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <time.h>
#include <poll.h>
#include <unistd.h>
#include <sound/asound.h>

#define PERIOD 480
#define BUFFER 4800
static int fails, tests;
static short rec[48000 * 2];
static void check(const char *what, int ok, const char *more) { tests++; if (!ok) fails++; printf("%s %s %s\n", ok ? "ok  " : "FAIL", what, more); fflush(stdout); }
static double now(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec + t.tv_nsec / 1e9; }

static struct snd_interval *iv(struct snd_pcm_hw_params *p, int n) { return &p->intervals[n - SNDRV_PCM_HW_PARAM_FIRST_INTERVAL]; }
static void set(struct snd_pcm_hw_params *p, int n, unsigned v) { iv(p, n)->min = iv(p, n)->max = v; iv(p, n)->integer = 1; }

static int setup(int fd, int access, unsigned long long stop)
{
	struct snd_pcm_hw_params p; memset(&p, 0, sizeof p);
	for (int i = 0; i < 3; i++) memset(&p.masks[i], 0xff, sizeof p.masks[i]);
	for (int i = 0; i < 12; i++) { p.intervals[i].min = 0; p.intervals[i].max = ~0u; }
	memset(&p.masks[0], 0, sizeof p.masks[0]); p.masks[0].bits[0] = 1u << access;
	memset(&p.masks[1], 0, sizeof p.masks[1]); p.masks[1].bits[0] = 1u << SNDRV_PCM_FORMAT_S16_LE;
	set(&p, SNDRV_PCM_HW_PARAM_CHANNELS, 2); set(&p, SNDRV_PCM_HW_PARAM_RATE, 48000);
	set(&p, SNDRV_PCM_HW_PARAM_PERIOD_SIZE, PERIOD); set(&p, SNDRV_PCM_HW_PARAM_BUFFER_SIZE, BUFFER);
	p.rmask = ~0u;
	if (ioctl(fd, SNDRV_PCM_IOCTL_HW_PARAMS, &p)) return -1;
	struct snd_pcm_sw_params s; memset(&s, 0, sizeof s);
	s.period_step = 1; s.avail_min = PERIOD; s.start_threshold = 1; s.stop_threshold = stop; s.boundary = 0;
	s.boundary = BUFFER; while (s.boundary * 2 < 0x3fffffffffffffffull) s.boundary *= 2;
	if (stop > BUFFER) s.stop_threshold = s.boundary;
	if (ioctl(fd, SNDRV_PCM_IOCTL_SW_PARAMS, &s)) return -2;
	return ioctl(fd, SNDRV_PCM_IOCTL_PREPARE) ? -3 : 0;
}

static int record(int fd, int frames)
{
	int n = 0;
	while (n < frames) {
		struct snd_xferi x = { 0, rec + 2 * n, frames - n };
		if (ioctl(fd, SNDRV_PCM_IOCTL_READI_FRAMES, &x)) return -errno;
		n += x.result;
	}
	return n;
}

/* least squares fit of a sine and a constant over 10 ms pieces: each piece is
 * short enough that the fade of the DC filter does not matter */
static double fit(int ch, double hz, int from, int to, double *noise)
{
	double worst = 0, sum = 0; int n = 0;
	for (int s = from; s + 2400 <= to; s += 2400, n++) {
		double a = 0, b = 0, m = 0;
		for (int i = 0; i < 2400; i++) { double v = rec[2 * (s + i) + ch], w = 2 * M_PI * hz * i / 48000; a += v * sin(w); b += v * cos(w); m += v; }
		a /= 1200; b /= 1200; m /= 2400;
		double e = 0;
		for (int i = 0; i < 2400; i++) { double w = 2 * M_PI * hz * i / 48000, d = rec[2 * (s + i) + ch] - m - a * sin(w) - b * cos(w); e += d * d; }
		e = sqrt(e / 2400); if (e > worst) worst = e;
		sum += sqrt(a * a + b * b);
	}
	*noise = worst; return sum / n;
}

static void judge(const char *what, int from, int to)
{
	char t[160], l[80]; double n1, n2, a = fit(0, 440, from, to, &n1), b = fit(1, 880, from, to, &n2), d = 0;
	for (int i = from; i < to; i++) d += rec[2 * i];
	d /= to - from;
	snprintf(t, sizeof t, "(440 Hz: %.0f noise %.1f, 880 Hz: %.0f noise %.1f, DC %.0f)", a, n1, b, n2, d);
	/* 0.02 and 0.01 of full scale, ten times louder */
	snprintf(l, sizeof l, "%s: both tones, no gaps", what);
	check(l, fabs(a - 6550) < 300 && fabs(b - 3276) < 150 && n1 < 40 && n2 < 40 && fabs(d) < 60, t);
}

int main(int argc, char **argv)
{
	int quick = argc > 1, fd = open("/dev/snd/pcmC0D0c", O_RDWR), r; char t[160];
	if (fd < 0) { perror("/dev/snd/pcmC0D0c"); return 1; }
	double a = now(); r = setup(fd, SNDRV_PCM_ACCESS_RW_INTERLEAVED, BUFFER);
	snprintf(t, sizeof t, "(%d, %.0f ms)", r, (now() - a) * 1000); check("prepare", r == 0, t);
	if (r) goto end;
	a = now(); r = record(fd, 48000); double took = now() - a;
	snprintf(t, sizeof t, "(%d frames in %.3f s)", r, took); check("one second of sound takes a second", r == 48000 && took > 0.95 && took < 1.1, t);
	judge("first recording", 24000, 48000);
	if (quick) goto end;

	int one = 1, zero = 0;
	r = ioctl(fd, SNDRV_PCM_IOCTL_PAUSE, one); usleep(300000); r |= ioctl(fd, SNDRV_PCM_IOCTL_PAUSE, zero);
	a = now(); int q = record(fd, 24000); took = now() - a;
	snprintf(t, sizeof t, "(%d, %d frames in %.3f s)", r, q, took); check("pause and resume", !r && q == 24000 && took > 0.35, t);
	judge("after the pause", 9600, 24000);

	usleep(200000); r = record(fd, 100); snprintf(t, sizeof t, "(%d)", r); check("not reading is an overrun", r == -EPIPE, t);
	r = ioctl(fd, SNDRV_PCM_IOCTL_PREPARE); q = record(fd, 36000); snprintf(t, sizeof t, "(%d, %d)", r, q); check("recovery from the overrun", !r && q == 36000, t);
	judge("after the overrun", 24000, 36000);

	int fd2 = open("/dev/snd/pcmC0D0c", O_RDWR); r = fd2 < 0 ? -1 : setup(fd2, SNDRV_PCM_ACCESS_RW_INTERLEAVED, BUFFER);
	check("a second program is refused", r != 0, ""); if (fd2 >= 0) close(fd2);
	close(fd);

	int good = 0; for (int i = 0; i < 20; i++) { fd = open("/dev/snd/pcmC0D0c", O_RDWR); if (setup(fd, SNDRV_PCM_ACCESS_RW_INTERLEAVED, BUFFER) == 0 && record(fd, 1000) == 1000) good++; close(fd); }
	snprintf(t, sizeof t, "(%d of 20)", good); check("open, record, close", good == 20, t);

	/* as PipeWire: mapped buffer, never stopping, the pointer asked for */
	fd = open("/dev/snd/pcmC0D0c", O_RDWR | O_NONBLOCK); r = setup(fd, SNDRV_PCM_ACCESS_MMAP_INTERLEAVED, ~0ull);
	short *m = mmap(0, BUFFER * 4, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
	r |= ioctl(fd, SNDRV_PCM_IOCTL_START); snprintf(t, sizeof t, "(%d, %s)", r, m == MAP_FAILED ? strerror(errno) : "mapped"); check("start with a mapped buffer", !r && m != MAP_FAILED, t);
	if (!r && m != MAP_FAILED) {
		struct snd_pcm_sync_ptr s; memset(&s, 0, sizeof s); unsigned long appl = 0; int n = 0; double end = now() + 3;
		while (n < 48000 && now() < end) {
			struct pollfd p = { fd, POLLIN, 0 }; poll(&p, 1, 100);
			s.flags = SNDRV_PCM_SYNC_PTR_HWSYNC; s.c.control.appl_ptr = appl; s.c.control.avail_min = PERIOD;
			if (ioctl(fd, SNDRV_PCM_IOCTL_SYNC_PTR, &s)) break;
			for (; appl < s.s.status.hw_ptr && n < 48000; appl++, n++) memcpy(rec + 2 * n, m + 2 * (appl % BUFFER), 4);
		}
		snprintf(t, sizeof t, "(%d frames)", n); check("mapped capture", n == 48000, t);
		judge("mapped capture", 24000, 48000);
	}
end:
	printf("%d checks, %d failed\n%s\n", tests, fails, fails ? "MIC-FAILED" : "MIC-OK");
	return fails != 0;
}
