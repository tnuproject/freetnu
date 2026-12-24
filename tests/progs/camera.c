/* camera: V4L2 on tests/qemu/devices/dev-testcam.c (usb-testcam): formats,
 * controls, buffers, whole pictures at the right rate, select, close. With
 * an argument (a device), only shows what it can do and takes 30 pictures. */
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <stdio.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <sys/time.h>
#include <time.h>
#include <unistd.h>
#include <linux/videodev2.h>

static int ran, failed;
static void check(const char *name, int ok) { ran++; if (!ok) failed++; printf("%s %s\n", ok ? "ok  " : "FAIL", name); fflush(stdout); }
static double now(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec + t.tv_nsec / 1e9; }
static struct { uint8_t *p; size_t n; } map[8];

static int set(int fd, uint32_t four, int w, int h, struct v4l2_format *f) {
    memset(f, 0, sizeof *f); f->type = 1; f->fmt.pix.pixelformat = four; f->fmt.pix.width = w; f->fmt.pix.height = h;
    return ioctl(fd, VIDIOC_S_FMT, f);
}
static int begin(int fd, int n) {
    struct v4l2_requestbuffers r = { .count = n, .type = 1, .memory = 1 };
    if (ioctl(fd, VIDIOC_REQBUFS, &r) || r.count < 2) return -1;
    for (unsigned i = 0; i < r.count; i++) {
        struct v4l2_buffer b = { .index = i, .type = 1, .memory = 1 };
        if (ioctl(fd, VIDIOC_QUERYBUF, &b)) return -1;
        map[i].n = b.length; map[i].p = mmap(0, b.length, PROT_READ | PROT_WRITE, MAP_SHARED, fd, b.m.offset);
        if (map[i].p == MAP_FAILED || ioctl(fd, VIDIOC_QBUF, &b)) return -1;
    }
    int t = 1; return ioctl(fd, VIDIOC_STREAMON, &t) ? -1 : (int)r.count;
}
static void end(int fd, int n) {
    int t = 1; ioctl(fd, VIDIOC_STREAMOFF, &t);
    for (int i = 0; i < n; i++) munmap(map[i].p, map[i].n);
    struct v4l2_requestbuffers r = { .count = 0, .type = 1, .memory = 1 }; ioctl(fd, VIDIOC_REQBUFS, &r);
}
/* `n` pictures; how many are not as sent. The rate goes to *fps, pictures left out to *lost. */
static int take(int fd, int n, int w, int h, double *fps, int *lost, uint32_t *used) {
    int bad = 0, last = -1, seq = -1; double t0 = 0; *lost = 0;
    for (int k = 0; k < n; k++) {
        struct pollfd p = { fd, POLLIN, 0 };
        if (poll(&p, 1, 5000) != 1) { printf("no picture within 5 s\n"); return n; }
        struct v4l2_buffer b = { .type = 1, .memory = 1 };
        if (ioctl(fd, VIDIOC_DQBUF, &b)) { perror("DQBUF"); return n; }
        double t = b.timestamp.tv_sec + b.timestamp.tv_usec / 1e6; if (k == 0) t0 = t; else if (k == n - 1) *fps = k / (t - t0);
        if (seq >= 0) *lost += b.sequence - seq - 1;
        seq = b.sequence; *used = b.bytesused;
        const uint8_t *d = map[b.index].p; int wrong = 0;
        if (w) {
            for (int y = 0; y < h; y++) for (int x = 0; x < w; x++) { const uint8_t *q = d + (y * w + x) * 2; if (x < 16 && y < 16 ? q[0] != d[0] : q[0] != 16 + 28 * (x * 8 / w) || q[1] != 128) wrong++; }
            if (d[0] == last) wrong++;
            last = d[0];
        } else if (d[0] != 0xff || d[1] != 0xd8) wrong = 1;
        if (wrong) { bad++; if (bad < 4) printf("picture %d (number %d): %d wrong pixels\n", k, b.sequence, wrong); }
        if (ioctl(fd, VIDIOC_QBUF, &b)) { perror("QBUF"); return n; }
    }
    return bad;
}

int main(int c, char **v) {
    const char *dev = c > 1 ? v[1] : "/dev/video0";
    int fd = open(dev, O_RDWR), e; struct v4l2_capability q; struct v4l2_format f; double fps = 0; int lost; uint32_t used;
    if (fd < 0) { perror(dev); return 2; }
    e = ioctl(fd, VIDIOC_QUERYCAP, &q);
    printf("%s: %s, %s\n", dev, q.driver, q.card);
    check("QUERYCAP: a camera with streaming", !e && (q.device_caps & V4L2_CAP_VIDEO_CAPTURE) && (q.device_caps & V4L2_CAP_STREAMING));
    int formats = 0, sizes = 0, rates = 0, yuyv = 0, mjpg = 0;
    for (struct v4l2_fmtdesc d = { .type = 1 }; !ioctl(fd, VIDIOC_ENUM_FMT, &d); d.index++) {
        formats++; yuyv |= d.pixelformat == V4L2_PIX_FMT_YUYV; mjpg |= d.pixelformat == V4L2_PIX_FMT_MJPEG;
        printf("  %.4s %s:", (char *)&d.pixelformat, d.description);
        for (struct v4l2_frmsizeenum s = { .pixel_format = d.pixelformat }; !ioctl(fd, VIDIOC_ENUM_FRAMESIZES, &s); s.index++) {
            sizes++; printf(" %dx%d (", s.discrete.width, s.discrete.height);
            for (struct v4l2_frmivalenum i = { .pixel_format = d.pixelformat, .width = s.discrete.width, .height = s.discrete.height }; !ioctl(fd, VIDIOC_ENUM_FRAMEINTERVALS, &i); i.index++) { rates++; printf(" %.4g", (double)i.discrete.denominator / i.discrete.numerator); }
            printf(" /s)");
        }
        printf("\n");
    }
    int ctrls = 0;
    for (struct v4l2_queryctrl k = { .id = V4L2_CTRL_FLAG_NEXT_CTRL }; !ioctl(fd, VIDIOC_QUERYCTRL, &k); k.id |= V4L2_CTRL_FLAG_NEXT_CTRL) { ctrls++; printf("  %s: %d..%d, default %d\n", k.name, k.minimum, k.maximum, k.default_value); }
    if (c > 1) {
        int n = set(fd, yuyv ? V4L2_PIX_FMT_YUYV : V4L2_PIX_FMT_MJPEG, 640, 480, &f) ? -1 : begin(fd, 4);
        e = n < 0 ? 30 : take(fd, 30, 0, 0, &fps, &lost, &used);
        printf("30 pictures of %dx%d, %.1f in a second, %d left out, %u bytes the last\n", f.fmt.pix.width, f.fmt.pix.height, fps, lost, used);
        return e == 30 && yuyv == 0;
    }
    check("formats, sizes and rates", formats == 2 && sizes == 3 && rates == 6);
    struct v4l2_control k = { V4L2_CID_BRIGHTNESS, 200 }, g = { V4L2_CID_BRIGHTNESS, 0 };
    check("a control", ctrls == 1 && !ioctl(fd, VIDIOC_S_CTRL, &k) && !ioctl(fd, VIDIOC_G_CTRL, &g) && g.value == 200);
    k.id = V4L2_CID_CONTRAST; check("a control it has not", ioctl(fd, VIDIOC_G_CTRL, &k) == -1 && errno == EINVAL);
    e = set(fd, V4L2_PIX_FMT_YUYV, 300, 200, &f);
    check("the nearest size", !e && f.fmt.pix.width == 320 && f.fmt.pix.height == 240 && f.fmt.pix.sizeimage == 153600 && f.fmt.pix.bytesperline == 640);
    struct v4l2_streamparm s = { .type = 1 }; s.parm.capture.timeperframe.numerator = 1; s.parm.capture.timeperframe.denominator = 10;
    e = ioctl(fd, VIDIOC_S_PARM, &s); check("ten pictures a second", !e && s.parm.capture.timeperframe.denominator == 10 * s.parm.capture.timeperframe.numerator);
    int n = begin(fd, 4); check("buffers, mapping, start", n == 4);
    struct pollfd p = { fd, POLLIN, 0 };
    int two = open(dev, O_RDWR); struct v4l2_requestbuffers r = { .count = 2, .type = 1, .memory = 1 };
    check("a second program: may look, may not take it", two >= 0 && !ioctl(two, VIDIOC_QUERYCAP, &q) && ioctl(two, VIDIOC_REQBUFS, &r) == -1 && errno == EBUSY); close(two);
    e = take(fd, 30, 320, 240, &fps, &lost, &used); printf("320x240: %.2f/s, %d left out\n", fps, lost);
    check("30 whole pictures of 320x240", e == 0); check("in their rate", fps > 8 && fps < 12);
    end(fd, n);
    check("nothing after the stop", poll(&p, 1, 0) == 1 && (p.revents & POLLERR));
    e = set(fd, V4L2_PIX_FMT_YUYV, 640, 480, &f); n = begin(fd, 3);
    e |= n < 0 ? 1 : take(fd, 20, 640, 480, &fps, &lost, &used); printf("640x480: %.2f/s, %d left out\n", fps, lost);
    check("20 whole pictures of 640x480", e == 0); end(fd, n);
    e = set(fd, V4L2_PIX_FMT_MJPEG, 640, 480, &f); n = begin(fd, 4);
    e |= n < 0 ? 1 : take(fd, 20, 0, 0, &fps, &lost, &used); printf("MJPEG: %.2f/s, %d left out, %u bytes\n", fps, lost, used);
    check("20 JPEG pictures", e == 0 && mjpg);
    close(fd);                                   /* without a stop: the next one can use it */
    fd = open(dev, O_RDWR | O_NONBLOCK); e = set(fd, V4L2_PIX_FMT_YUYV, 320, 240, &f); n = begin(fd, 4);
    struct v4l2_buffer b = { .type = 1, .memory = 1 };
    check("used again after a close; O_NONBLOCK", !e && n == 4 && ioctl(fd, VIDIOC_DQBUF, &b) == -1 && errno == EAGAIN);
    close(fd);
    printf(failed ? "CAMERA-FAILED %d of %d\n" : "CAMERA-OK %d/%d\n", failed ? failed : ran, ran);
    return failed != 0;
}
