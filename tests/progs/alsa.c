/* What alsa-lib does to open a sound card: hardware parameters for one size of
 * period and buffer, then software parameters with its own "boundary" (the
 * largest multiple of the buffer that is a power of two times it), then sound.
 *   alsa [/dev/snd/pcmC0D0p]      "alsa: N wrong" at the end */
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <time.h>
#include <unistd.h>

struct iv { uint32_t min, max, flags; };
struct hw { uint32_t flags, masks[3][8], mres[5][8]; struct iv i[12], ires[9]; uint32_t rmask, cmask, info, msbits, num, den; unsigned long fifo; unsigned char res[64]; };
struct sw { int tstamp; uint32_t step, sleep; unsigned long avail_min, xfer, start, stop, silence_th, silence, boundary; uint32_t proto, type; unsigned char res[56]; };
struct xf { long result; void *buf; unsigned long frames; };
#define HW_REFINE _IOWR('A', 0x10, struct hw)
#define HW_PARAMS _IOWR('A', 0x11, struct hw)
#define HW_FREE   _IO('A', 0x12)
#define SW_PARAMS _IOWR('A', 0x13, struct sw)
#define PREPARE   _IO('A', 0x40)
#define DROP      _IO('A', 0x43)
#define WRITEI    _IOW('A', 0x50, struct xf)
#define STATUS    _IOR('A', 0x20, struct st)
struct st { int state, pad; struct timespec trigger, now; unsigned long appl, hw; long delay; unsigned long avail, max, over; int suspended, res0; unsigned char res[64]; };
static void show(int fd, int i, long got) {
    int e = errno; struct st s; memset(&s, 0, sizeof s); struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t);
    ioctl(fd, STATUS, &s);
    printf("write %d: %ld frames; state %d hw %lu appl %lu avail %lu, %ld us since the start\n", i, got, s.state, s.hw, s.appl, s.avail, (s.now.tv_sec - s.trigger.tv_sec) * 1000000 + (s.now.tv_nsec - s.trigger.tv_nsec) / 1000);
    errno = e;
}
static void one(struct hw *h, int i, uint32_t v) { h->i[i - 8] = (struct iv){ v, v, 4 }; h->rmask |= 1u << i; }

int main(int n, char **v) {
    static const int sizes[][2] = { { 1024, 2048 }, { 1024, 4096 }, { 256, 1024 }, { 512, 8192 }, { 2048, 8192 }, { 1024, 16384 }, { 480, 1920 }, { 441, 1764 }, { 1200, 4800 } };
    int wrong = 0, fd = open(n > 1 ? v[1] : "/dev/snd/pcmC0D0p", O_RDWR);
    if (fd < 0) { perror("open"); return 1; }
    for (unsigned k = 0; k < sizeof sizes / sizeof *sizes; k++) {
        struct hw h; memset(&h, 0, sizeof h);
        memset(h.masks, 0xff, sizeof h.masks);
        for (int i = 0; i < 12; i++) h.i[i] = (struct iv){ 0, UINT_MAX, 0 };
        h.rmask = ~0u;
        memset(h.masks, 0, sizeof h.masks);
        h.masks[0][0] = 1 << 3; h.masks[1][0] = 1 << 2; h.masks[2][0] = 1; /* RW_INTERLEAVED, S16_LE, STD */
        one(&h, 10, 2); one(&h, 11, 48000); one(&h, 13, sizes[k][0]); one(&h, 17, sizes[k][1]);
        const char *at = "HW_REFINE";
        struct sw s; memset(&s, 0, sizeof s);
        int r = ioctl(fd, HW_REFINE, &h);
        if (!r) { at = "HW_PARAMS"; r = ioctl(fd, HW_PARAMS, &h); }
        if (!r) {
            unsigned long b = sizes[k][1];
            while (b * 2 <= LONG_MAX - (unsigned long)sizes[k][1]) b *= 2;
            s.step = 1; s.avail_min = sizes[k][0]; s.xfer = 1; s.start = 1; s.stop = sizes[k][1]; s.boundary = b; s.proto = 0x2000f;
            at = "SW_PARAMS"; r = ioctl(fd, SW_PARAMS, &s);
            if (!r && s.boundary != b) { at = "the boundary"; r = -1; errno = 0; }
        }
        if (!r) { at = "PREPARE"; r = ioctl(fd, PREPARE); }
        static short snd[2 * 16384];
        for (int i = 0; !r && i < 6; i++) { struct xf x = { 0, snd, sizes[k][0] }; at = "WRITEI"; errno = 0; r = ioctl(fd, WRITEI, &x); if (!r && x.result != sizes[k][0]) r = -1; if (r) show(fd, i, x.result); }
        printf("%s period %d buffer %d%s%s (%s)\n", r ? "WRONG" : "ok   ", sizes[k][0], sizes[k][1], r ? ": " : "", r ? at : "", r ? strerror(errno) : "sound");
        wrong += r != 0;
        ioctl(fd, DROP); ioctl(fd, HW_FREE);
    }
    printf("alsa: %d wrong\n", wrong);
    return wrong != 0;
}
