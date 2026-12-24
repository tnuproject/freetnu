/* The xe driver through /dev/dri/renderD128, without Mesa: what it says
 * about the card, buffers, address spaces, and commands that the engines
 * run. Needs only what QEMU's intel-xe-test (tests/qemu/devices) simulates,
 * so nothing here draws; it runs on a real card, too.
 *
 *   xetest [DEVICE]          all checks
 *   xetest hang [DEVICE]     a batch that jumps into nowhere: the queue is
 *                            banned, the others go on
 *
 * Exit status 0 and "xetest: all N checks passed" when everything holds. */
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
#include <drm/xe_drm.h>

static int fd, checks, failed, ver;
static uint32_t dev_id;
static const char *kind[] = { "render", "copy", "video decode", "video enhance", "compute" };

static int check(int ok, const char *what) { checks++; if (!ok) { failed++; printf("FAILED: %s (errno %d: %s)\n", what, errno, strerror(errno)); } return ok; }
static int xioctl(unsigned long r, void *a) { int e; do e = ioctl(fd, r, a); while (e < 0 && (errno == EINTR || errno == EAGAIN)); return e; }
static double now(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec + t.tv_nsec / 1e9; }

static void *query(uint32_t what, uint32_t *size)
{
    struct drm_xe_device_query q = { .query = what };
    if (xioctl(DRM_IOCTL_XE_DEVICE_QUERY, &q) || !q.size) return NULL;
    void *p = calloc(1, q.size);
    q.data = (uintptr_t)p;
    if (xioctl(DRM_IOCTL_XE_DEVICE_QUERY, &q)) { free(p); return NULL; }
    if (size) *size = q.size;
    return p;
}
struct bo { uint32_t handle; uint64_t size, at; void *map; };
static struct bo bo_new(uint64_t size, uint32_t placement, int wc, uint32_t vm)
{
    struct bo b = { .size = size };
    struct drm_xe_gem_create c = { .size = size, .placement = placement, .vm_id = vm, .cpu_caching = wc ? DRM_XE_GEM_CPU_CACHING_WC : DRM_XE_GEM_CPU_CACHING_WB };
    if (!check(xioctl(DRM_IOCTL_XE_GEM_CREATE, &c) == 0, "a buffer")) return b;
    b.handle = c.handle;
    struct drm_xe_gem_mmap_offset m = { .handle = c.handle };
    if (!check(xioctl(DRM_IOCTL_XE_GEM_MMAP_OFFSET, &m) == 0, "its mmap offset")) return b;
    b.map = mmap(NULL, size, PROT_READ | PROT_WRITE, MAP_SHARED, fd, m.offset);
    if (!check(b.map != MAP_FAILED, "its mapping")) b.map = NULL;
    return b;
}
static void bo_free(struct bo *b) { struct drm_gem_close c = { .handle = b->handle }; if (b->map) munmap(b->map, b->size); xioctl(DRM_IOCTL_GEM_CLOSE, &c); }
static uint32_t syncobj(void) { struct drm_syncobj_create c = { 0 }; check(xioctl(DRM_IOCTL_SYNCOBJ_CREATE, &c) == 0, "a syncobj"); return c.handle; }
static int wait_for(uint32_t h, double seconds)
{
    struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t);
    struct drm_syncobj_wait w = { .handles = (uintptr_t)&h, .count_handles = 1, .timeout_nsec = t.tv_sec * 1000000000ll + t.tv_nsec + (int64_t)(seconds * 1e9), .flags = DRM_SYNCOBJ_WAIT_FLAGS_WAIT_FOR_SUBMIT };
    return xioctl(DRM_IOCTL_SYNCOBJ_WAIT, &w);
}
static void reset(uint32_t h) { struct drm_syncobj_array a = { .handles = (uintptr_t)&h, .count_handles = 1 }; xioctl(DRM_IOCTL_SYNCOBJ_RESET, &a); }
static int bind(uint32_t vm, struct bo *b, uint64_t at, uint32_t op, uint32_t sync)
{
    struct drm_xe_sync s = { .type = DRM_XE_SYNC_TYPE_SYNCOBJ, .flags = DRM_XE_SYNC_FLAG_SIGNAL, .handle = sync };
    struct drm_xe_vm_bind v = { .vm_id = vm, .num_binds = 1, .num_syncs = 1, .syncs = (uintptr_t)&s,
        .bind = { .obj = op == DRM_XE_VM_BIND_OP_MAP ? b->handle : 0, .range = b->size, .addr = at, .op = op, .pat_index = ver >= 20 ? 1 : 0 } };
    b->at = at; reset(sync);
    return xioctl(DRM_IOCTL_XE_VM_BIND, &v) || wait_for(sync, 5);
}
static uint32_t queue(uint32_t vm, struct drm_xe_engine_class_instance e)
{
    struct drm_xe_exec_queue_create c = { .width = 1, .num_placements = 1, .vm_id = vm, .instances = (uintptr_t)&e };
    return xioctl(DRM_IOCTL_XE_EXEC_QUEUE_CREATE, &c) ? 0 : c.exec_queue_id;
}
static int run(uint32_t q, uint64_t at, uint32_t in, uint32_t out)
{
    struct drm_xe_sync s[2] = { { .type = DRM_XE_SYNC_TYPE_SYNCOBJ, .flags = DRM_XE_SYNC_FLAG_SIGNAL, .handle = out }, { .type = DRM_XE_SYNC_TYPE_SYNCOBJ, .handle = in } };
    struct drm_xe_exec e = { .exec_queue_id = q, .num_syncs = in ? 2 : 1, .syncs = (uintptr_t)s, .address = at, .num_batch_buffer = 1 };
    return xioctl(DRM_IOCTL_XE_EXEC, &e);
}
/* MI_STORE_DATA_IMM of one dword, and the end of the batch */
static uint32_t *store(uint32_t *c, uint64_t at, uint32_t v) { *c++ = 0x20u << 23 | 2; *c++ = at; *c++ = at >> 32; *c++ = v; return c; }
static uint32_t *copy(uint32_t *c, uint64_t to, uint64_t from, uint32_t rows)
{
    uint32_t t = ver >= 12 && dev_id >> 8 != 0x9a ? 3u << 30 : 0;
    *c++ = 2u << 29 | 0x42 << 22 | 8; *c++ = 3 << 24 | 4096 | t; *c++ = 0; *c++ = rows << 16 | 1024;
    *c++ = to; *c++ = to >> 32; *c++ = 0; *c++ = 4096; *c++ = from; *c++ = from >> 32;
    return c;
}
static uint32_t *end(uint32_t *c) { *c++ = 0x0a << 23; *c++ = 0; return c; }

int main(int argc, char **argv)
{
    int hang = argc > 1 && !strcmp(argv[1], "hang");
    const char *path = argc > 1 + hang ? argv[1 + hang] : "/dev/dri/renderD128";
    fd = open(path, O_RDWR | O_CLOEXEC);
    if (fd < 0) { perror(path); return 2; }
    char name[32] = "";
    struct drm_version v = { .name_len = sizeof name - 1, .name = name };
    check(xioctl(DRM_IOCTL_VERSION, &v) == 0 && !strcmp(name, "xe"), "the driver is xe");

    struct drm_xe_query_config *cfg = query(DRM_XE_DEVICE_QUERY_CONFIG, NULL);
    struct drm_xe_query_mem_regions *mem = query(DRM_XE_DEVICE_QUERY_MEM_REGIONS, NULL);
    struct drm_xe_query_engines *eng = query(DRM_XE_DEVICE_QUERY_ENGINES, NULL);
    struct drm_xe_query_gt_list *gts = query(DRM_XE_DEVICE_QUERY_GT_LIST, NULL);
    uint32_t topo_size = 0; uint8_t *topo = query(DRM_XE_DEVICE_QUERY_GT_TOPOLOGY, &topo_size);
    if (!check(cfg && mem && eng && gts && topo, "the queries")) return 1;
    dev_id = cfg->info[DRM_XE_QUERY_CONFIG_REV_AND_DEVICE_ID] & 0xffff;
    printf("card %04x, %llu-bit addresses\n", dev_id, (unsigned long long)cfg->info[DRM_XE_QUERY_CONFIG_VA_BITS]);
    for (unsigned i = 0; i < gts->num_gt; i++) printf("GT %u: type %u, IP %u.%02u, clock %u Hz\n", gts->gt_list[i].gt_id, gts->gt_list[i].type, gts->gt_list[i].ip_ver_major, gts->gt_list[i].ip_ver_minor, gts->gt_list[i].reference_clock);
    ver = gts->gt_list[0].ip_ver_major;
    uint32_t sys = 0, vram = 0;
    for (unsigned i = 0; i < mem->num_mem_regions; i++) {
        printf("memory %u: class %u, %llu MiB, %llu used\n", mem->mem_regions[i].instance, mem->mem_regions[i].mem_class, (unsigned long long)mem->mem_regions[i].total_size >> 20, (unsigned long long)mem->mem_regions[i].used >> 20);
        if (mem->mem_regions[i].mem_class == DRM_XE_MEM_REGION_CLASS_SYSMEM) sys |= 1 << mem->mem_regions[i].instance; else vram |= 1 << mem->mem_regions[i].instance;
    }
    check(sys, "system memory is a region");
    for (uint32_t o = 0; o + sizeof(struct drm_xe_query_topology_mask) <= topo_size;) {
        struct drm_xe_query_topology_mask *t = (void *)(topo + o);
        printf("GT %u topology %u: %02x (%u bytes)\n", t->gt_id, t->type, t->mask[0], t->num_bytes);
        o += sizeof *t + t->num_bytes;
    }

    struct drm_xe_vm_create vc = { .flags = 0 };
    check(xioctl(DRM_IOCTL_XE_VM_CREATE, &vc) == 0, "an address space");
    uint32_t vm = vc.vm_id, so = syncobj(), dep = syncobj();
    struct bo batch = bo_new(65536, sys, 0, 0), data = bo_new(2 << 20, vram ? vram : sys, vram != 0, vm), big = bo_new(8 << 20, sys, 1, vm);
    if (failed) return 1;
    check(bind(vm, &batch, 0x100000, DRM_XE_VM_BIND_OP_MAP, so) == 0, "binding 64 KiB");
    check(bind(vm, &data, 0x40000000, DRM_XE_VM_BIND_OP_MAP, so) == 0, "binding 2 MiB");
    check(bind(vm, &big, 0x7f0000000000, DRM_XE_VM_BIND_OP_MAP, so) == 0, "binding 8 MiB, high up");
    volatile uint32_t *d = data.map;

    if (hang) {
        struct drm_xe_engine_class_instance *e = &eng->engines[0].instance;
        uint32_t bad = queue(vm, *e), good = queue(vm, *e);
        check(bad && good, "two queues");
        double t = now();
        check(run(bad, 0x123456000, 0, so) == 0, "a batch at an address without memory");
        int r = wait_for(so, 30);
        printf("the wait ended after %.1f s: %s\n", now() - t, r ? strerror(errno) : "signalled");
        struct drm_xe_exec_queue_get_property p = { .exec_queue_id = bad, .property = DRM_XE_EXEC_QUEUE_GET_PROPERTY_BAN };
        check(xioctl(DRM_IOCTL_XE_EXEC_QUEUE_GET_PROPERTY, &p) == 0 && p.value == 1, "the queue is banned");
        reset(so); errno = 0;
        check(run(bad, batch.at, 0, so) != 0 && errno == ECANCELED, "it takes no more work");
        end(store(batch.map, data.at + 64, 0x600d));
        reset(so);
        check(run(good, batch.at, 0, so) == 0 && wait_for(so, 10) == 0 && d[16] == 0x600d, "the other queue works");
        goto out;
    }
    for (unsigned i = 0; i < eng->num_engines; i++) {
        struct drm_xe_engine_class_instance *e = &eng->engines[i].instance;
        char what[64]; snprintf(what, sizeof what, "%s %u of GT %u", e->engine_class < 5 ? kind[e->engine_class] : "?", e->engine_instance, e->gt_id);
        if (e->engine_class > 4) continue;
        uint32_t q = queue(vm, *e);
        if (!check(q != 0, what)) continue;
        end(store(store(batch.map, data.at + 4096 + i * 4, 0xc0de0000 + i), data.at + 4, i));
        reset(so);
        int ok = run(q, batch.at, 0, so) == 0 && wait_for(so, 10) == 0;
        ok = ok && d[1024 + i] == 0xc0de0000 + i && d[1] == i;
        check(ok, what); printf("%s: %s\n", what, ok ? "ran a batch" : "FAILED");
        if (e->engine_class == DRM_XE_ENGINE_CLASS_COPY && ok) {
            uint32_t *b = big.map; int wrong = 0;
            for (int k = 0; k < 1 << 18; k++) b[k] = k * 2654435761u ^ i;
            end(copy(copy(batch.map, data.at + (1 << 20), big.at, 256), big.at + (4 << 20), data.at + (1 << 20), 256));
            reset(so);
            check(run(q, batch.at, 0, so) == 0 && wait_for(so, 10) == 0, "copies");
            for (int k = 0; k < 1 << 18; k++) wrong += b[k + (1 << 20)] != (k * 2654435761u ^ i) || d[k + (1 << 18)] != (k * 2654435761u ^ i);
            check(!wrong, "1 MiB copied there and back is the same"); if (wrong) printf("%d words differ\n", wrong);
        }
        if (i == 0) {           /* a chain: each batch waits for the one before */
            double t = now(); int n = 500, good = 1; uint32_t *c = batch.map;
            for (int k = 0; k < 8; k++) end(store(c + k * 16, data.at + 8192 + k * 4, k + 1));
            struct drm_syncobj_create first = { .flags = DRM_SYNCOBJ_CREATE_SIGNALED }; xioctl(DRM_IOCTL_SYNCOBJ_CREATE, &first);
            uint32_t prev = first.handle;
            for (int k = 0; k < n && good; k++) { uint32_t next = k & 1 ? so : dep; reset(next); good = run(q, batch.at + (k & 7) * 64, prev, next) == 0; if (k & 1) good = good && wait_for(so, 10) == 0; prev = next; }
            check(good && wait_for(prev, 10) == 0, "500 batches in a chain");
            for (int k = 0; k < 8; k++) good = good && d[2048 + k] == k + 1;
            check(good, "all of them wrote"); printf("%d batches in %.0f ms\n", n, (now() - t) * 1e3);
        }
        struct drm_xe_exec_queue_destroy x = { .exec_queue_id = q }; check(xioctl(DRM_IOCTL_XE_EXEC_QUEUE_DESTROY, &x) == 0, "destroying a queue");
    }
    /* buffers come and go */
    double t = now(); int good = 1;
    for (int k = 0; k < 300 && good; k++) {
        struct bo b = bo_new(65536 << (k & 3), vram && (k & 4) ? vram : sys, 1, 0);
        memset(b.map, k, 4096);
        good = bind(vm, &b, 0x200000000 + (uint64_t)k * (2 << 20), DRM_XE_VM_BIND_OP_MAP, so) == 0;
        if (k & 1) good = good && bind(vm, &b, b.at, DRM_XE_VM_BIND_OP_UNMAP, so) == 0;
        bo_free(&b);
    }
    check(good, "300 buffers bound and freed"); printf("300 buffers in %.0f ms\n", (now() - t) * 1e3);
    /* sharing: a descriptor of the buffer, and back */
    struct drm_prime_handle p = { .handle = batch.handle, .flags = DRM_CLOEXEC | DRM_RDWR };
    check(xioctl(DRM_IOCTL_PRIME_HANDLE_TO_FD, &p) == 0 && lseek(p.fd, 0, SEEK_END) == 65536, "a buffer as a descriptor");
    struct drm_prime_handle back = { .fd = p.fd };
    check(xioctl(DRM_IOCTL_PRIME_FD_TO_HANDLE, &back) == 0 && back.handle == batch.handle, "and back"); close(p.fd);
    struct drm_syncobj_handle sh = { .handle = so, .flags = DRM_SYNCOBJ_HANDLE_TO_FD_FLAGS_EXPORT_SYNC_FILE, .fd = -1 };
    check(xioctl(DRM_IOCTL_SYNCOBJ_HANDLE_TO_FD, &sh) == 0, "a fence as a descriptor");
    struct pollfd pf = { .fd = sh.fd, .events = POLLIN }; check(poll(&pf, 1, 1000) == 1 && pf.revents & POLLIN, "poll sees it signalled"); close(sh.fd);
out:
    bo_free(&batch); bo_free(&data); bo_free(&big);
    struct drm_xe_vm_destroy vd = { .vm_id = vm }; check(xioctl(DRM_IOCTL_XE_VM_DESTROY, &vd) == 0, "the end of the address space");
    if (failed) printf("xetest: %d of %d checks FAILED\n", failed, checks); else printf("xetest: all %d checks passed\n", checks);
    return failed != 0;
}
