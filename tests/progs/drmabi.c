/* The requests to a graphics card whose structures are not the same for a
 * 32-bit program, on any card (docs/testing.md). Built for both. */
#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <unistd.h>

struct version { int major, minor, patch; size_t name_len; char *name; size_t date_len; char *date; size_t desc_len; char *desc; };
struct unique { size_t len; char *unique; };
struct client { int idx, auth; unsigned long pid, uid, magic, iocs; };
struct vblank { uint32_t type, sequence; long sec, usec; };
struct fb2 { uint32_t fb_id, width, height, format, flags, handles[4], pitches[4], offsets[4]; uint64_t modifier[4]; };
struct dumb { uint32_t height, width, bpp, flags, handle, pitch; uint64_t size; };
struct mapdumb { uint32_t handle, pad; uint64_t offset; };
struct res { uint64_t fbs, crtcs, conns, encs; uint32_t nfb, ncrtc, nconn, nenc, minw, maxw, minh, maxh; };
struct cap { uint64_t cap, value; };
struct getparam { int param; int *value; };

static int bad, all;
#define CHECK(x) do { all++; if (!(x)) { bad++; printf("drmabi: line %d: %s (errno %d)\n", __LINE__, #x, errno); } } while (0)

int main(int argc, char **argv)
{
    char name[33] = "", date[33] = "", desc[65] = "", uniq[65] = "";
    int fd = open(argc > 1 ? argv[1] : "/dev/dri/card0", O_RDWR | O_CLOEXEC);
    if (fd < 0) { perror("card"); return 1; }

    /* as libdrm does it: the lengths first, then the strings */
    struct version v;
    memset(&v, 0, sizeof v);
    CHECK(ioctl(fd, _IOWR('d', 0, struct version), &v) == 0);
    CHECK(v.name_len > 0 && v.name_len < 32 && v.date_len < 32 && v.desc_len < 64);
    size_t n = v.name_len;
    v.name = name; v.date = date; v.desc = desc;
    CHECK(ioctl(fd, _IOWR('d', 0, struct version), &v) == 0);
    CHECK(strlen(name) == n && v.name == name && v.major >= 0 && v.major < 100);

    struct unique u = { sizeof uniq - 1, uniq };
    CHECK(ioctl(fd, _IOWR('d', 1, struct unique), &u) == 0 && u.unique == uniq);

    struct client c;
    memset(&c, 0, sizeof c);
    int r = ioctl(fd, _IOWR('d', 5, struct client), &c);
    CHECK(r == 0 || errno == EINVAL);

    struct cap k = { 1, 0 };            /* dumb buffers */
    CHECK(ioctl(fd, _IOWR('d', 0x0c, struct cap), &k) == 0 && k.value == 1);
    struct res rs;
    memset(&rs, 0, sizeof rs);
    CHECK(ioctl(fd, _IOWR('d', 0xa0, struct res), &rs) == 0 && rs.ncrtc > 0 && rs.maxw >= 640);

    struct dumb d = { .width = 640, .height = 480, .bpp = 32 };
    CHECK(ioctl(fd, _IOWR('d', 0xb2, struct dumb), &d) == 0 && d.pitch >= 2560 && d.size >= 2560 * 480);
    struct mapdumb m = { d.handle };
    CHECK(ioctl(fd, _IOWR('d', 0xb3, struct mapdumb), &m) == 0);
    volatile uint32_t *px = mmap(NULL, d.size, PROT_READ | PROT_WRITE, MAP_SHARED, fd, m.offset);
    CHECK(px != MAP_FAILED);
    if (px != MAP_FAILED) { px[0] = 0x123456; px[640 * 479] = 0x654321; CHECK(px[0] == 0x123456 && px[640 * 479] == 0x654321); }
    struct fb2 f = { .width = 640, .height = 480, .format = 0x34325258 /* XR24 */, .handles = { d.handle }, .pitches = { d.pitch } };
    CHECK(ioctl(fd, _IOWR('d', 0xb8, struct fb2), &f) == 0 && f.fb_id != 0 && f.width == 640 && f.handles[0] == d.handle);
    uint32_t id = f.fb_id;
    CHECK(ioctl(fd, _IOWR('d', 0xaf, uint32_t), &id) == 0);

    struct vblank b = { 0, 0, 0, 0 };   /* what the counter says now */
    r = ioctl(fd, _IOWR('d', 0x3a, struct vblank), &b);
    CHECK(r == 0 || errno == EINVAL || errno == EOPNOTSUPP);
    if (r == 0) CHECK(b.sec >= 0 && b.usec >= 0 && b.usec < 1000000);

    int chip = -1;
    struct getparam g = { 4 /* CHIPSET_ID */, &chip };
    if (strcmp(name, "i915") == 0) CHECK(ioctl(fd, _IOWR('d', 0x46, struct getparam), &g) == 0 && chip > 0);

    printf("drmabi: %d-bit, driver %s %d.%d.%d, at %s, vblank %s\n", (int)sizeof(long) * 8, name, v.major, v.minor, v.patch, uniq, r == 0 ? "yes" : "no");
    if (bad) printf("drmabi: %d of %d checks FAILED\n", bad, all); else printf("drmabi: all %d checks passed\n", all);
    return bad != 0;
}
