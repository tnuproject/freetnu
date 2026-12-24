/* The nouveau driver through /dev/dri/card0, without Mesa: what it says
 * about the card, buffers that move between the card's memory and the
 * computer's, the copy engine fed the old way (a list of buffers with every
 * push) and the new one (an address space the program manages, as NVK does),
 * and a picture on the screen with page flips. Needs only what QEMU's
 * nvidia-test (tests/qemu/devices) simulates; it runs on a real card of the
 * Kepler to Pascal generations, too.
 *
 *   nouveautest [keep] [DEVICE]      keep: the last picture stays for 5 s
 *
 * Exit status 0 and "nouveautest: all N checks passed" when everything holds. */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <time.h>
#include <unistd.h>
#include <drm/drm.h>
#include <drm/nouveau_drm.h>

static const char *dev = "/dev/dri/card0";
static int fd, checks, failed;
static uint32_t copy_class;

static int check(int ok, const char *what) { checks++; if (!ok) { failed++; printf("FAILED: %s (errno %d: %s)\n", what, errno, strerror(errno)); } return ok; }
static int xioctl(unsigned long r, void *a) { int e; do e = ioctl(fd, r, a); while (e < 0 && (errno == EINTR || errno == EAGAIN)); return e; }
static double now(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec + t.tv_nsec / 1e9; }
static uint64_t param(uint64_t p, const char *what) { struct drm_nouveau_getparam g = { .param = p }; check(xioctl(DRM_IOCTL_NOUVEAU_GETPARAM, &g) == 0, what); return g.value; }

struct bo { uint32_t handle, *map; uint64_t size, at; };
static struct bo bo_new(uint64_t size, uint32_t domain, const char *what)
{
    struct bo b = { .size = size };
    struct drm_nouveau_gem_new n = { .info = { .size = size, .domain = domain | NOUVEAU_GEM_DOMAIN_MAPPABLE }, .align = 0x1000 };
    if (!check(xioctl(DRM_IOCTL_NOUVEAU_GEM_NEW, &n) == 0, what)) return b;
    b.handle = n.info.handle; b.at = n.info.offset;
    b.map = mmap(NULL, size, PROT_READ | PROT_WRITE, MAP_SHARED, fd, n.info.map_handle);
    if (!check(b.map != MAP_FAILED, "its mapping")) b.map = NULL;
    return b;
}
static void bo_free(struct bo *b) { struct drm_gem_close c = { .handle = b->handle }; if (b->map) munmap(b->map, b->size); check(xioctl(DRM_IOCTL_GEM_CLOSE, &c) == 0, "closing a buffer"); }
static void fill(struct bo *b, uint32_t seed) { for (uint64_t i = 0; i < b->size / 4; i++) b->map[i] = seed + i * 2654435761u; }
static int holds(struct bo *b, uint32_t seed, uint64_t size) { for (uint64_t i = 0; i < size / 4; i++) if (b->map[i] != seed + (uint32_t)i * 2654435761u) { printf("word %llu is %08x\n", (unsigned long long)i, b->map[i]); return 0; } return 1; }

static int channel(void)
{
    struct drm_nouveau_channel_alloc a = { .fb_ctxdma_handle = ~0u, .tt_ctxdma_handle = 0x30 /* the copy engines */ };
    if (!check(xioctl(DRM_IOCTL_NOUVEAU_CHANNEL_ALLOC, &a) == 0, "a channel for the copy engine")) return -1;
    /* the object that takes the copy engine's commands */
    struct { uint8_t version, type, pad[4], owner, route; uint64_t token, object; uint8_t v, p[6], r; uint64_t t, o; uint32_t handle, oclass; } __attribute__((packed))
        n = { .type = 2, .owner = 0xff, .route = 0xff, .token = a.channel, .o = 0x1000 + a.channel, .handle = 0xbeef0000 + a.channel, .oclass = copy_class };
    _Static_assert(sizeof n == 56, "nvif_ioctl_new_v0");
    check(xioctl(_IOC(_IOC_READ | _IOC_WRITE, DRM_IOCTL_BASE, DRM_COMMAND_BASE + DRM_NOUVEAU_NVIF, sizeof n), &n) == 0, "the copy engine's object");
    return a.channel;
}
static void channel_free(int ch) { struct drm_nouveau_channel_free f = { .channel = ch }; check(xioctl(DRM_IOCTL_NOUVEAU_CHANNEL_FREE, &f) == 0, "freeing the channel"); }

/* Commands for the copy engine: `rows` pages. */
static uint32_t copy(uint32_t *c, uint64_t to, uint64_t from, uint32_t rows)
{
    uint32_t n = 0;
    c[n++] = 0x20018000; c[n++] = copy_class;                               /* SET_OBJECT on subchannel 4 */
    c[n++] = 0x20088100; c[n++] = from >> 32; c[n++] = from; c[n++] = to >> 32; c[n++] = to;
    c[n++] = 4096; c[n++] = 4096; c[n++] = 4096; c[n++] = rows;
    c[n++] = 0x800080c0 | 0x386 << 16;                                      /* LAUNCH_DMA: linear, flush, several lines */
    return n * 4;
}

static void old_way(void)
{
    struct bo a = bo_new(1 << 20, NOUVEAU_GEM_DOMAIN_GART, "a buffer in the computer's memory");
    struct bo b = bo_new(1 << 20, NOUVEAU_GEM_DOMAIN_VRAM, "a buffer in the card's memory");
    struct bo p = bo_new(4096, NOUVEAU_GEM_DOMAIN_GART, "a buffer for commands");
    int ch = channel();
    if (!a.map || !b.map || !p.map || ch < 0) return;
    fill(&a, 7); memset(b.map, 0, b.size);
    check(holds(&a, 7, a.size), "the computer's memory holds what was written");
    double t = now();
    for (int i = 0; i < 20; i++) {
        struct bo *from = i & 1 ? &b : &a, *to = i & 1 ? &a : &b;
        fill(from, i); memset(to->map, 0, 4096);
        uint32_t len = copy(p.map, to->at, from->at, 256);
        struct drm_nouveau_gem_pushbuf_bo l[3] = {
            { .handle = p.handle, .read_domains = NOUVEAU_GEM_DOMAIN_GART, .valid_domains = NOUVEAU_GEM_DOMAIN_GART },
            { .handle = a.handle, .read_domains = i & 1 ? 0 : 4, .write_domains = i & 1 ? 4 : 0, .valid_domains = NOUVEAU_GEM_DOMAIN_GART },
            { .handle = b.handle, .read_domains = i & 1 ? 2 : 0, .write_domains = i & 1 ? 0 : 2, .valid_domains = NOUVEAU_GEM_DOMAIN_VRAM } };
        struct drm_nouveau_gem_pushbuf_push s = { .bo_index = 0, .length = len };
        struct drm_nouveau_gem_pushbuf r = { .channel = ch, .nr_buffers = 3, .buffers = (uintptr_t)l, .nr_push = 1, .push = (uintptr_t)&s };
        struct drm_nouveau_gem_cpu_prep w = { .handle = to->handle };
        if (!check(xioctl(DRM_IOCTL_NOUVEAU_GEM_PUSHBUF, &r) == 0, "commands for the copy engine") || !check(xioctl(DRM_IOCTL_NOUVEAU_GEM_CPU_PREP, &w) == 0, "waiting for them")) break;
        struct drm_nouveau_gem_cpu_fini f = { .handle = to->handle }; xioctl(DRM_IOCTL_NOUVEAU_GEM_CPU_FINI, &f);
        if (!check(holds(to, i, to->size), i & 1 ? "copied from the card" : "copied to the card")) break;
    }
    printf("20 copies of 1 MiB, one after the other: %.1f ms\n", (now() - t) * 1000);
    channel_free(ch);
    bo_free(&a); bo_free(&b); bo_free(&p);
}

/* The memory of the card fills up: what is not used moves out. */
static void moving(uint64_t vram)
{
    enum { N = 64 }; static struct bo b[N];
    uint64_t size = vram / 32 & ~0xfffffull;
    int n;
    if (size > 16 << 20) return;
    for (n = 0; n < N; n++) {
        b[n] = bo_new(size, NOUVEAU_GEM_DOMAIN_VRAM, "one more buffer than the card's memory holds");
        if (!b[n].map) return;
        for (uint32_t i = 0; i < 1024; i++) b[n].map[i] = n * 1000 + i;
    }
    int ok = 1;
    for (n = 0; n < N; n++) for (uint32_t i = 0; i < 1024; i++) ok &= b[n].map[i] == n * 1000 + i;
    check(ok, "buffers that had to move hold what was written");
    printf("%d buffers of %llu MiB in %llu MiB of memory\n", N, (unsigned long long)size >> 20, (unsigned long long)vram >> 20);
    for (n = 0; n < N; n++) bo_free(&b[n]);
}

static void new_way(void)
{
    int old = fd;
    fd = open(dev, O_RDWR | O_CLOEXEC);
    struct drm_nouveau_vm_init v = { .kernel_managed_addr = 1ull << 38, .kernel_managed_size = 1ull << 38 };
    if (!check(xioctl(DRM_IOCTL_NOUVEAU_VM_INIT, &v) == 0, "an address space of the program")) goto out;
    int ch = channel();
    struct bo a = bo_new(1 << 20, NOUVEAU_GEM_DOMAIN_GART, "a buffer in the computer's memory");
    struct bo b = bo_new(1 << 20, NOUVEAU_GEM_DOMAIN_VRAM, "a buffer in the card's memory");
    struct bo p = bo_new(4096, NOUVEAU_GEM_DOMAIN_GART, "a buffer for commands");
    if (ch < 0 || !a.map || !b.map || !p.map) goto out;
    struct drm_nouveau_vm_bind_op op[3] = { { .handle = a.handle, .addr = 0x10000000, .range = a.size }, { .handle = b.handle, .addr = 0x20000000, .range = b.size }, { .handle = p.handle, .addr = 0x30000000, .range = p.size } };
    struct drm_nouveau_vm_bind bind = { .op_count = 3, .op_ptr = (uintptr_t)op };
    check(xioctl(DRM_IOCTL_NOUVEAU_VM_BIND, &bind) == 0, "three buffers in it");
    struct drm_syncobj_create c = { 0 }; check(xioctl(DRM_IOCTL_SYNCOBJ_CREATE, &c) == 0, "a syncobj");
    fill(&a, 99); memset(b.map, 0, b.size);
    struct drm_nouveau_exec_push push = { .va = 0x30000000, .va_len = copy(p.map, 0x20000000, 0x10000000, 256) };
    struct drm_nouveau_sync sig = { .flags = DRM_NOUVEAU_SYNC_SYNCOBJ, .handle = c.handle };
    struct drm_nouveau_exec e = { .channel = ch, .push_count = 1, .push_ptr = (uintptr_t)&push, .sig_count = 1, .sig_ptr = (uintptr_t)&sig };
    check(xioctl(DRM_IOCTL_NOUVEAU_EXEC, &e) == 0, "commands in it");
    struct drm_syncobj_wait w = { .handles = (uintptr_t)&c.handle, .count_handles = 1, .timeout_nsec = (now() + 5) * 1e9, .flags = DRM_SYNCOBJ_WAIT_FLAGS_WAIT_FOR_SUBMIT };
    check(xioctl(DRM_IOCTL_SYNCOBJ_WAIT, &w) == 0, "their syncobj");
    check(holds(&b, 99, b.size), "copied through the program's addresses");
    for (int i = 0; i < 3; i++) { op[i].op = DRM_NOUVEAU_VM_BIND_OP_UNMAP; op[i].handle = 0; }
    check(xioctl(DRM_IOCTL_NOUVEAU_VM_BIND, &bind) == 0, "taking them out again");
    channel_free(ch);
    bo_free(&a); bo_free(&b); bo_free(&p);
out:
    close(fd); fd = old;
}

struct fb { uint32_t handle, id, pitch, *map; uint64_t size; };
static struct fb screen(uint32_t w, uint32_t h)
{
    struct fb f = { 0 };
    struct drm_mode_create_dumb c = { .width = w, .height = h, .bpp = 32 };
    if (!check(xioctl(DRM_IOCTL_MODE_CREATE_DUMB, &c) == 0, "a buffer for the screen")) return f;
    f.handle = c.handle; f.pitch = c.pitch; f.size = c.size;
    struct drm_mode_fb_cmd a = { .width = w, .height = h, .pitch = c.pitch, .bpp = 32, .depth = 24, .handle = c.handle };
    check(xioctl(DRM_IOCTL_MODE_ADDFB, &a) == 0, "its framebuffer"); f.id = a.fb_id;
    struct drm_mode_map_dumb m = { .handle = c.handle };
    check(xioctl(DRM_IOCTL_MODE_MAP_DUMB, &m) == 0, "its mmap offset");
    f.map = mmap(NULL, c.size, PROT_READ | PROT_WRITE, MAP_SHARED, fd, m.offset);
    if (!check(f.map != MAP_FAILED, "its mapping")) f.map = NULL;
    return f;
}
static void paint(struct fb *f, uint32_t w, uint32_t h, int step)
{
    for (uint32_t y = 0; y < h; y++) for (uint32_t x = 0; x < w; x++)
        f->map[y * (f->pitch / 4) + x] = y < h / 2 ? (x * 255 / w) << 16 | (y * 510 / h) << 8 | step * 20 : (((x + step * 16) / 64 + y / 64) & 1 ? 0xf0f0f0 : 0x203040);
}
static void picture(int keep)
{
    uint32_t crtcs[8], conns[16], encs[16], fbs[16];
    struct drm_mode_card_res r = { .crtc_id_ptr = (uintptr_t)crtcs, .count_crtcs = 8, .connector_id_ptr = (uintptr_t)conns, .count_connectors = 16, .encoder_id_ptr = (uintptr_t)encs, .count_encoders = 16, .fb_id_ptr = (uintptr_t)fbs, .count_fbs = 16 };
    if (!check(xioctl(DRM_IOCTL_MODE_GETRESOURCES, &r) == 0, "the screens")) return;
    printf("%u pipes, %u connectors, up to %ux%u\n", r.count_crtcs, r.count_connectors, r.max_width, r.max_height);
    for (uint32_t i = 0; i < r.count_connectors; i++) {
        static struct drm_mode_modeinfo modes[64];
        struct drm_mode_get_connector c = { .connector_id = conns[i] };
        if (!check(xioctl(DRM_IOCTL_MODE_GETCONNECTOR, &c) == 0, "a connector") || c.connection != 1 || !c.count_modes || c.count_modes > 64) continue;
        c.modes_ptr = (uintptr_t)modes; c.count_props = c.count_encoders = 0;
        check(xioctl(DRM_IOCTL_MODE_GETCONNECTOR, &c) == 0, "its modes");
        struct drm_mode_modeinfo *m = &modes[0];
        printf("connector %u: %u modes, %ux%u@%u\n", conns[i], c.count_modes, m->hdisplay, m->vdisplay, m->vrefresh);
        struct drm_mode_crtc was = { .crtc_id = crtcs[0] }; xioctl(DRM_IOCTL_MODE_GETCRTC, &was);
        struct fb f[2] = { screen(m->hdisplay, m->vdisplay), screen(m->hdisplay, m->vdisplay) };
        if (!f[0].map || !f[1].map) return;
        paint(&f[0], m->hdisplay, m->vdisplay, 0);
        struct drm_mode_crtc s = { .crtc_id = crtcs[0], .fb_id = f[0].id, .set_connectors_ptr = (uintptr_t)&conns[i], .count_connectors = 1, .mode = *m, .mode_valid = 1 };
        check(xioctl(DRM_IOCTL_MODE_SETCRTC, &s) == 0, "the picture on the screen");
        /* a cursor: a white square with a hole */
        struct drm_mode_create_dumb cd = { .width = 64, .height = 64, .bpp = 32 };
        if (check(xioctl(DRM_IOCTL_MODE_CREATE_DUMB, &cd) == 0, "a buffer for the cursor")) {
            struct drm_mode_map_dumb cm = { .handle = cd.handle }; xioctl(DRM_IOCTL_MODE_MAP_DUMB, &cm);
            uint32_t *p = mmap(NULL, cd.size, PROT_READ | PROT_WRITE, MAP_SHARED, fd, cm.offset);
            if (p != MAP_FAILED) for (int y = 0; y < 64; y++) for (int x = 0; x < 64; x++) p[y * cd.pitch / 4 + x] = x < 32 && y < 32 && !(x > 8 && x < 24 && y > 8 && y < 24) ? 0xffffffff : 0;
            struct drm_mode_cursor cu = { .flags = DRM_MODE_CURSOR_BO | DRM_MODE_CURSOR_MOVE, .crtc_id = crtcs[0], .x = 200, .y = 120, .width = 64, .height = 64, .handle = cd.handle };
            check(xioctl(DRM_IOCTL_MODE_CURSOR, &cu) == 0, "the cursor");
        }
        double t = now(); int flips = 0;
        for (; flips < 30; flips++) {
            struct fb *n = &f[~flips & 1];
            paint(n, m->hdisplay, flips < 8 ? m->vdisplay : 1, flips);
            struct drm_mode_crtc_page_flip p = { .crtc_id = crtcs[0], .fb_id = n->id, .flags = DRM_MODE_PAGE_FLIP_EVENT };
            if (!check(xioctl(DRM_IOCTL_MODE_PAGE_FLIP, &p) == 0, "a page flip")) break;
            struct pollfd w = { .fd = fd, .events = POLLIN }; char ev[256];
            if (!check(poll(&w, 1, 2000) == 1 && read(fd, ev, sizeof ev) >= (int)sizeof(struct drm_event_vblank) && ((struct drm_event *)ev)->type == DRM_EVENT_FLIP_COMPLETE, "its event")) break;
        }
        printf("%d page flips: %.1f a second\n", flips, flips / (now() - t));
        if (keep) sleep(5);
        was.set_connectors_ptr = (uintptr_t)&conns[i]; was.count_connectors = 1;
        if (was.fb_id) check(xioctl(DRM_IOCTL_MODE_SETCRTC, &was) == 0, "the picture from before");
        for (int k = 0; k < 2; k++) { munmap(f[k].map, f[k].size); check(xioctl(DRM_IOCTL_MODE_RMFB, &f[k].id) == 0, "removing a framebuffer"); struct drm_mode_destroy_dumb d = { .handle = f[k].handle }; check(xioctl(DRM_IOCTL_MODE_DESTROY_DUMB, &d) == 0, "and its buffer"); }
    }
}

int main(int argc, char **argv)
{
    int keep = 0;
    for (int i = 1; i < argc; i++) if (!strcmp(argv[i], "keep")) keep = 1; else dev = argv[i];
    if ((fd = open(dev, O_RDWR | O_CLOEXEC)) < 0) { perror(dev); return 1; }
    char name[32] = ""; struct drm_version v = { .name = name, .name_len = sizeof name - 1 };
    xioctl(DRM_IOCTL_VERSION, &v);
    if (strcmp(name, "nouveau")) { printf("%s is of the driver %s\n", dev, name); return 1; }
    uint64_t chip = param(NOUVEAU_GETPARAM_CHIPSET_ID, "the chip"), vram = param(NOUVEAU_GETPARAM_FB_SIZE, "the size of its memory");
    copy_class = chip < 0x110 ? 0xa0b5 : chip < 0x130 ? 0xb0b5 : 0xc0b5;
    printf("nouveau %d.%d.%d, chip %llx, %llu MiB\n", v.version_major, v.version_minor, v.version_patchlevel, (unsigned long long)chip, (unsigned long long)vram >> 20);
    old_way();
    new_way();
    moving(vram);
    picture(keep);
    close(fd);
    if (failed) printf("nouveautest: %d of %d checks failed\n", failed, checks);
    else printf("nouveautest: all %d checks passed\n", checks);
    return failed != 0;
}
