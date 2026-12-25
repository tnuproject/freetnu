/*
 * intel-xe-test: an Intel graphics card as far as its driver can see it
 * without a screen or shaders, for the tests of FreeTNU's xe.
 *
 * Goes into hw/misc (system_ss.add(files('dev-testxe.c')) in meson.build).
 * Simulated: the register file with two GTs, forcewake, the interrupt tree
 * and its MSI, the GGTT, the GuC (it "boots" after its firmware was copied,
 * answers through the mailbox and the command transport buffers, registers
 * and schedules contexts), and engines that run rings and batches through
 * the page tables of the context: memory writes, register loads, copies,
 * fills, user interrupts. 3D and compute commands are skipped. Tiger Lake can
 * do without the GuC: then its engines take contexts through their submit
 * queue (execlists), run them bit by bit, let one interrupt another, wait at
 * semaphores, can be kept busy for ever and be reset.
 *
 * -device intel-xe-test[,id=0x64a0][,vram=SIZE]: 0x64a0 Lunar Lake (default),
 * 0xb080 Panther Lake, 0x9a49 Tiger Lake; 0xe20b Battlemage with vram=1G.
 *
 * What the driver does wrong is reported on standard error as "xe: ERROR".
 *
 * SPDX-License-Identifier: GPL-2.0-or-later
 */
#include "qemu/osdep.h"
#include "qemu/timer.h"
#include "qemu/units.h"
#include "qapi/error.h"
#include "hw/pci/pci_device.h"
#include "hw/pci/msi.h"
#include "hw/core/qdev-properties.h"
#include "system/dma.h"
#include "system/memory.h"

#define TYPE_XE_TEST "intel-xe-test"
OBJECT_DECLARE_SIMPLE_TYPE(XeTest, XE_TEST)

#define XLOG(...) do { fprintf(stderr, "xe: " __VA_ARGS__); fputc('\n', stderr); } while (0)
#define XERR(...) XLOG("ERROR: " __VA_ARGS__)

#define MMIO_SIZE (16 * MiB)
#define GGTT_AT   (8 * MiB)
#define MEDIA     0x380000

typedef struct { bool used, enabled; uint32_t id, class, mask; uint64_t lrca; } XeCtx;
typedef struct {
    bool running;
    uint64_t desc[2], buf[2];      /* 0: host to GuC, 1: GuC to host */
    uint32_t size[2];
    bool ctb;
    XeCtx ctx[64];
} XeGuc;

/* an engine without the GuC (Tiger Lake): where a context is, and the queue */
typedef struct { uint64_t lrca; uint32_t head; int depth; uint64_t at[4]; bool gg[4]; } XePos;
typedef struct {
    uint32_t base; int class, inst;
    uint64_t sq[2], port[2];       /* submitted; what runs and what is next */
    bool load, arb, stopped, stuck, waits;
    int n;
    XePos c, saved[64];            /* saved: interrupted inside a batch */
    uint32_t wr;                   /* the last event written */
    int64_t from;                  /* the context is being restored until then */
} XeEls;

struct XeTest {
    PCIDevice pci;
    MemoryRegion mmio, vram, aperture;
    uint32_t *reg;                 /* the whole BAR, the GGTT included */
    uint8_t *vptr;
    uint32_t id;
    uint64_t vram_size, local;     /* the card's memory; what BAR 2 shows of it, or of stolen memory */
    int ver;                       /* graphics version * 100 */
    bool two_gts, verbose;
    XeGuc guc[2];
    QEMUTimer *work;
    uint32_t kick;                 /* the GuCs that were notified */
    uint32_t pend[2], identity[2], intr[2][32];
    bool master;
    uint64_t jobs, dwords;
    XeEls els[5];
    QEMUTimer *step;
    uint64_t switches, interrupted, resets, stalls;
};

/* ---- interrupts ---- */

static void xe_irq_update(XeTest *s)
{
    if (s->master && (s->pend[0] | s->pend[1]) && msi_enabled(&s->pci)) msi_notify(&s->pci, 0);
}
static void xe_raise(XeTest *s, int bank, int bit, int class, int inst, int what)
{
    s->intr[bank][bit] = (s->intr[bank][bit] & 0xffff) | (1u << 31) | (inst << 20) | (class << 16) | what;
    s->pend[bank] |= 1u << bit;
    xe_irq_update(s);
}

/* ---- memory as the card sees it ---- */

static bool xe_mem(XeTest *s, uint64_t pa, bool local, void *buf, size_t n, bool write)
{
    if (local) {
        if (pa + n > s->local) { XERR("local memory address %#lx", (unsigned long)pa); return false; }
        if (write) memcpy(s->vptr + pa, buf, n); else memcpy(buf, s->vptr + pa, n);
        if (write) memory_region_set_dirty(&s->vram, pa, n);
        return true;
    }
    return pci_dma_rw(&s->pci, pa, buf, n, write ? DMA_DIRECTION_FROM_DEVICE : DMA_DIRECTION_TO_DEVICE, MEMTXATTRS_UNSPECIFIED) == MEMTX_OK;
}
static bool xe_ggtt(XeTest *s, uint64_t va, void *buf, size_t n, bool write)
{
    while (n) {
        size_t k = MIN(n, 4096 - (va & 4095));
        uint64_t pte;
        if (va >= 4 * GiB) { XERR("GGTT address %#lx", (unsigned long)va); return false; }
        memcpy(&pte, (uint8_t *)s->reg + GGTT_AT + (va >> 12) * 8, 8);
        if (!(pte & 1)) { XERR("GGTT address %#lx is not mapped (%s)", (unsigned long)va, write ? "write" : "read"); return false; }
        if (!xe_mem(s, (pte & 0xfffffffff000ull) | (va & 4095), s->local && (pte & 2), buf, k, write)) return false;
        va += k; buf = (uint8_t *)buf + k; n -= k;
    }
    return true;
}
static uint32_t xe_gr32(XeTest *s, uint64_t va) { uint32_t v = 0; xe_ggtt(s, va, &v, 4, false); return v; }
static void xe_gw32(XeTest *s, uint64_t va, uint32_t v) { xe_ggtt(s, va, &v, 4, true); }

/* a program's address: `root` is the context's PDP0 */
static bool xe_ppgtt(XeTest *s, uint64_t root, uint64_t va, void *buf, size_t n, bool write)
{
    while (n) {
        uint64_t e = root, size = 0;
        int level = s->ver >= 2000 ? 4 : 3;
        for (;; level--) {
            int shift = 12 + 9 * level;
            bool compact = level == 0 && (size & 1);
            uint64_t at = (e & 0xfffffffff000ull) + (compact ? ((va >> 16) & 31) * 8 : ((va >> shift) & 511) * 8);
            bool local = s->vram_size != 0;     /* tables are always in the card's memory, if it has any */
            if (!xe_mem(s, at, local, &e, 8, false)) return false;
            if (!(e & 1)) { if (e & (1 << 9)) goto null; XERR("address %#lx is not mapped (level %d, %s)", (unsigned long)va, level, write ? "write" : "read"); return false; }
            if (e & (1 << 9)) goto null;
            size = level == 1 && (e & (1 << 6));
            if (level == 0 || ((e & (1 << 7)) && level <= 2 && level > 0)) {
                uint64_t page = level == 0 ? (compact ? 16 : 12) : shift, mask = (1ull << page) - 1;
                size_t k = MIN(n, mask + 1 - (va & mask));
                if (write && !(e & 2)) { XERR("address %#lx is read-only", (unsigned long)va); return false; }
                if (!xe_mem(s, (e & 0xfffffffff000ull & ~mask) | (va & mask), s->local && (e & (1 << 11)), buf, k, write)) return false;
                va += k; buf = (uint8_t *)buf + k; n -= k;
                break;
            }
        }
        continue;
null:   {
            size_t k = MIN(n, 4096 - (va & 4095));
            if (!write) memset(buf, 0, k);
            va += k; buf = (uint8_t *)buf + k; n -= k;
        }
    }
    return true;
}

/* ---- engines ---- */

typedef struct { uint64_t root, status; int class, inst, gt; uint32_t base; } XeEng;
static uint64_t xe_now(void) { return qemu_clock_get_ns(QEMU_CLOCK_VIRTUAL) * 192 / 10000; }

static bool xe_rw(XeTest *s, XeEng *e, bool gg, uint64_t va, void *b, size_t n, bool w)
{
    va &= 0xffffffffffffull;
    return gg ? xe_ggtt(s, va, b, n, w) : xe_ppgtt(s, e->root, va, b, n, w);
}
static uint32_t *xe_creg(XeTest *s, uint32_t r) { return &s->reg[(r & (MMIO_SIZE / 2 - 1)) / 4]; }
static uint32_t xe_cs_read(XeTest *s, uint32_t r)
{
    if ((r & 0xfff) == 0x358 || (r & 0xfff) == 0x3a8) return xe_now();
    return *xe_creg(s, r);
}
static uint32_t xe_len(uint32_t d)
{
    switch (d >> 29) {
    case 0: return ((d >> 23) & 0x3f) < 0x10 ? 1 : ((d >> 23) & 0x3f) == 0x20 ? (d & 0x3ff) + 2 : ((d >> 23) & 0x3f) == 0x26 ? (d & 0x3f) + 2 : (d & 0xff) + 2;
    case 3: return (d >> 16) == 0x6904 || (d >> 16) == 0x680b || (d >> 16) == 0x6800 ? 1 : (d & 0xff) + 2;
    default: return (d & 0xff) + 2;
    }
}
static void xe_raise_engine(XeTest *s, int c, int inst, int what)
{
    static const struct { int bank, bit, dir; } where[] = { { 0, 0, 1 }, { 1, 0, 1 }, { 1, 31, -1 }, { 0, 15, -1 }, { 0, 0, 0 }, { 0, 4, 1 } };
    /* 0 render, 1 video, 2 enhance, 3 copy, 5 compute */
    if (c > 5) return;
    if (c == 4) xe_raise(s, 0, 31, 4, 6, what);
    else if (c == 3 && inst == 8) xe_raise(s, 0, 23, 3, 8, what);
    else xe_raise(s, where[c].bank, where[c].bit + where[c].dir * inst, c, inst, what);
}
/* returns false when the engine cannot go on */
static bool xe_exec(XeTest *s, XeEng *e, const uint32_t *d, uint32_t n, uint64_t *batch)
{
    uint32_t op = (d[0] >> 23) & 0x3f;
    uint64_t a = n > 2 ? (d[1] & ~3u) | (uint64_t)d[2] << 32 : 0;
    *batch = 0;
    s->dwords += n;
    if (d[0] >> 29 == 0) switch (op) {
    case 0x02: xe_raise_engine(s, e->class, e->inst, 1); return true;       /* MI_USER_INTERRUPT */
    case 0x20: return xe_rw(s, e, d[0] & (1 << 22), a, (void *)&d[3], (n - 3) * 4, true);
    case 0x22: for (uint32_t i = 1; i + 1 < n; i += 2) *xe_creg(s, d[i] + ((d[0] & (1 << 19)) ? e->base : 0)) = d[i + 1]; return true;
    case 0x24: case 0x29: {
        uint32_t r = d[1] + ((d[0] & (1 << 19)) ? e->base : 0), v = xe_cs_read(s, r);
        uint64_t at = (d[2] & ~3u) | (uint64_t)d[3] << 32;
        bool ok = xe_rw(s, e, d[0] & (1 << 22), at, &v, 4, op == 0x24);
        if (op == 0x29) *xe_creg(s, r) = v;
        return ok;
    }
    case 0x2a: *xe_creg(s, d[2] + ((d[0] & (1 << 19)) ? e->base : 0)) = xe_cs_read(s, d[1] + ((d[0] & (1 << 18)) ? e->base : 0)); return true;
    case 0x26: if ((d[0] >> 14 & 3) == 1 && (d[0] & (1 << 21))) return xe_ggtt(s, e->status + (d[1] & 0xff8), (void *)&d[3], (n - 3) * 4, true);
        if ((d[0] >> 14 & 3) == 1) return xe_rw(s, e, d[1] & 4, (d[1] & ~7u) | (uint64_t)d[2] << 32, (void *)&d[3], (n - 3) * 4, true); return true;
    case 0x2e: { uint32_t v; return xe_rw(s, e, d[0] & (1 << 22), (d[3] & ~3u) | (uint64_t)d[4] << 32, &v, 4, false) && xe_rw(s, e, d[0] & (1 << 21), a, &v, 4, true); }
    case 0x1c: {    /* MI_SEMAPHORE_WAIT */
        uint32_t v = 0; uint64_t at = (d[2] & ~3u) | (uint64_t)d[3] << 32;
        int c = d[0] >> 12 & 7; bool ok;
        if (!xe_rw(s, e, d[0] & (1 << 22), at, &v, 4, false)) return false;
        ok = c == 0 ? v > d[1] : c == 1 ? v >= d[1] : c == 2 ? v < d[1] : c == 3 ? v <= d[1] : c == 4 ? v == d[1] : v != d[1];
        if (!ok) XERR("semaphore at %#lx is %#x, the wait is for %#x: the simulation does not wait", (unsigned long)at, v, d[1]);
        return ok;
    }
    case 0x31: *batch = a; return true;
    default: return true;
    }
    if (d[0] >> 16 == 0x7a00 && n >= 6 && (d[1] >> 14 & 3) == 1) /* PIPE_CONTROL, write */
        return (d[1] & (1 << 21)) ? xe_ggtt(s, e->status + (d[2] & 0xff8), (void *)&d[4], 8, true) : xe_rw(s, e, d[1] & (1 << 24), (d[2] & ~7u) | (uint64_t)d[3] << 32, (void *)&d[4], 8, true);
    if (d[0] >> 29 == 2) {
        g_autofree uint8_t *b = NULL;
        uint32_t what = d[0] >> 22 & 0x7f;
        if (e->class == 4) {    /* the GSC: load its firmware, take a message */
            uint32_t *status = &s->reg[0x116c40 / 4], h[9] = { 0 };
            if (what == 1) {
                if (*status & (1 << 9)) XERR("the GSC was loaded twice");
                XLOG("GSC firmware loaded, %u KiB of memory for it", (d[3] & 0x7fffffff) * 4);
                *status = 1 << 9 | 5;
                return true;
            }
            if (what != 0 || !xe_ggtt(s, d[1] | (uint64_t)d[2] << 32, h, 36, false)) return what != 0;
            if (h[0] != 0xa578875a) { XERR("a GSC message without its marker"); return false; }
            XLOG("GSC message for client %u, %u bytes", h[1] & 0xff, d[3]);
            {
                uint32_t out[16] = { h[0], h[1], h[2], h[3], 0, 0, 64, 0, 0, 0, 1 | 5 << 16, 0 };
                if ((h[1] & 0xff) == 17) s->reg[0x116c68 / 4] |= 1 << 19;       /* HuC, authenticated */
                return xe_ggtt(s, d[4] | (uint64_t)d[5] << 32, out, 64, true);
            }
        }
        if (what == 0x42) {     /* fast copy: always whole rows here */
            uint32_t pitch = d[1] & 0xffff, rows = d[3] >> 16;
            uint64_t to = d[4] | (uint64_t)d[5] << 32, from = d[8] | (uint64_t)d[9] << 32;
            b = g_malloc(pitch * rows);
            return xe_rw(s, e, false, from, b, pitch * rows, false) && xe_rw(s, e, false, to, b, pitch * rows, true);
        }
        if (what == 0x44) {     /* fast colour fill */
            uint32_t pitch = (d[1] & 0x3ffff) + 1, rows = d[3] >> 16;
            b = g_malloc0(pitch * rows);
            for (uint32_t i = 0; i < pitch * rows / 4; i++) ((uint32_t *)b)[i] = d[7];
            return xe_rw(s, e, false, d[4] | (uint64_t)d[5] << 32, b, pitch * rows, true);
        }
        if (what == 0x5b) {     /* memory set */
            uint32_t w = d[1] + 1, rows = (d[0] & (1 << 17)) ? d[2] + 1 : 1;
            b = g_malloc(w * rows); memset(b, d[6] >> 24, w * rows);
            return xe_rw(s, e, false, d[4] | (uint64_t)d[5] << 32, b, w * rows, true);
        }
        if (what == 0x5a) {     /* memory copy */
            uint32_t w = d[1] + 1, rows = (d[0] & (3 << 17)) ? d[2] + 1 : 1;
            b = g_malloc(w * rows);
            return xe_rw(s, e, false, d[5] | (uint64_t)d[6] << 32, b, w * rows, false) && xe_rw(s, e, false, d[7] | (uint64_t)d[8] << 32, b, w * rows, true);
        }
    }
    return true;
}
static bool xe_batch(XeTest *s, XeEng *e, uint64_t at, bool gg, int depth)
{
    for (int i = 0; i < 1 << 20; i++) {
        uint32_t d[1026]; uint32_t n; uint64_t next;
        if (!xe_rw(s, e, gg, at, d, 4, false)) { XERR("batch at %#lx: unreadable", (unsigned long)at); return false; }
        if (d[0] >> 23 == 0x0a) return true;    /* MI_BATCH_BUFFER_END */
        n = xe_len(d[0]);
        if (n > 1 && !xe_rw(s, e, gg, at + 4, d + 1, (n - 1) * 4, false)) return false;
        if (!xe_exec(s, e, d, n, &next)) { XERR("class %d batch at %#lx: %08x", e->class, (unsigned long)at, d[0]); return false; }
        at += n * 4;
        if (d[0] >> 23 == 0x31) {
            bool g = !(d[0] & (1 << 8));
            if ((d[0] & (1 << 22)) && depth < 3) { if (!xe_batch(s, e, next, g, depth + 1)) return false; }
            else { at = next; gg = g; }
        }
    }
    XERR("a batch without an end"); return false;
}
static void xe_run(XeTest *s, int gt, XeCtx *c)
{
    static const uint32_t base[] = { 0x2000, 0x1c0000, 0x1c8000, 0x22000, 0, 0x1a000 };
    uint64_t regs = c->lrca + 4096, ring_at = regs;
    int head_i = 5, tail_i = 7, start_i = 9, ctl_i = 11;
    uint32_t start, ctl, size, head, tail;
    XeEng e = { .class = c->class, .inst = c->mask ? ctz32(c->mask) : 0, .gt = gt };
    /* GuC's classes: 0 render, 1 video, 2 enhance, 3 copy, 4 compute, 5 GSC */
    static const int hw[] = { 0, 1, 2, 3, 5, 4 };
    e.class = hw[c->class % 6];
    if (e.class == 3 && e.inst == 1 && s->ver >= 2000) e.inst = 8;    /* the second copy engine */
    e.base = base[e.class]; e.status = c->lrca;
    if (xe_gr32(s, regs + 4 * 3) & (1 << 4)) {
        ring_at = xe_gr32(s, regs + 4 * 0x27) & ~4095u;
        head_i = 3; tail_i = 5; start_i = 7; ctl_i = 11;
    }
    e.root = (uint64_t)xe_gr32(s, regs + 4 * 0x31) << 32 | xe_gr32(s, regs + 4 * 0x33);
    start = xe_gr32(s, ring_at + 4 * start_i); ctl = xe_gr32(s, ring_at + 4 * ctl_i);
    head = xe_gr32(s, ring_at + 4 * head_i) & 0x1ffffc; tail = xe_gr32(s, ring_at + 4 * tail_i) & 0x1ffff8;
    size = (ctl & 0x1ff000) + 4096;
    if (!(ctl & 1)) { XERR("context %u: its ring is not valid (control %#x)", c->id, ctl); return; }
    if (s->verbose) XLOG("GT%d context %u class %d: ring %#x+%#x head %#x tail %#x root %#lx", gt, c->id, e.class, start, size, head, tail, (unsigned long)e.root);
    if (head != tail) s->jobs++;
    if (head >= size || tail >= size) { XERR("context %u: head %#x, tail %#x of a ring of %#x", c->id, head, tail, size); return; }
    for (uint32_t words = 0; head != tail;) {
        uint32_t d[260], n; uint64_t next;
        d[0] = xe_gr32(s, start + head); n = xe_len(d[0]);
        for (uint32_t i = 1; i < n; i++) d[i] = xe_gr32(s, start + (head + i * 4) % size);
        if (!xe_exec(s, &e, d, n, &next)) { XERR("context %u ring at %#x: %08x", c->id, head, d[0]); return; }
        head = (head + n * 4) % size;
        if ((words += n) > size / 4) { XERR("context %u ran past its tail %#x (class %d)", c->id, tail, e.class); for (uint32_t i = 0; i < tail / 4 + 2 && i < 40; i++) fprintf(stderr, " %08x", xe_gr32(s, start + i * 4)); fprintf(stderr, "\n"); return; }
        if (d[0] >> 23 == 0x31 && !xe_batch(s, &e, next, !(d[0] & (1 << 8)), 0)) return;
    }
    xe_gw32(s, ring_at + 4 * head_i, head);
    xe_gw32(s, regs + 4 * 0x23, xe_now());
}

/* ---- execlists: Tiger Lake's engines without the GuC ---- */

enum { ELS_IDLE = 0x7ff, ELS_EVENTS = 12 };
static const struct { uint32_t base; int class, inst; } els_engines[5] = { { 0x2000, 0, 0 }, { 0x22000, 3, 0 }, { 0x1c0000, 1, 0 }, { 0x1d0000, 1, 2 }, { 0x1c8000, 2, 0 } };
static uint32_t els_id(uint64_t desc) { return desc >> 37 & 0x7ff; }

static void els_event(XeTest *s, XeEls *x, uint32_t to, uint32_t away, bool queue)
{
    uint64_t hws = s->reg[(x->base + 0x80) / 4] & ~4095u;
    uint32_t e[2] = { to << 15 | queue, away << 15 };
    x->wr = (x->wr + 1) % ELS_EVENTS;
    s->switches++;
    if (s->verbose) XLOG("engine %#x: event %u, %#x after %#x%s", x->base, x->wr, to, away, queue ? ", a new queue" : "");
    xe_ggtt(s, hws + 0x40 + 8 * x->wr, e, 8, true);
    xe_ggtt(s, hws + 0xbc, &x->wr, 4, true);
    xe_raise_engine(s, x->class, x->inst, 1 << 8);
}
/* a context leaves the engine: its place in the ring goes to its image, that in a batch stays here */
static void els_leave(XeTest *s, XeEls *x)
{
    uint64_t regs = x->c.lrca + 4096;
    if (s->verbose) XLOG("engine %#x: context %#lx left at %#x of %#x, depth %d at %#lx%s", x->base, (unsigned long)x->c.lrca, x->c.head, xe_gr32(s, regs + 4 * 7), x->c.depth, (unsigned long)(x->c.depth ? x->c.at[x->c.depth - 1] : 0), x->waits ? ", waiting" : "");
    xe_gw32(s, regs + 4 * 5, x->c.head);
    xe_gw32(s, regs + 4 * 3, xe_gr32(s, regs + 4 * 3) & ~1u);
    xe_gw32(s, regs + 4 * 0x23, xe_now());
    if (!x->c.depth) return;
    s->interrupted++;
    for (int i = 0; i < 64; i++) if (!x->saved[i].lrca || x->saved[i].lrca == x->c.lrca) { x->saved[i] = x->c; return; }
    XERR("too many interrupted contexts for the simulation");
}
static void els_enter(XeTest *s, XeEls *x)
{
    uint64_t lrca = x->port[0] & 0xfffff000, regs = lrca + 4096;
    bool fresh = xe_gr32(s, regs + 4 * 3) & 1;      /* do not restore: the driver has begun it anew */
    x->c = (XePos) { .lrca = lrca, .head = xe_gr32(s, regs + 4 * 5) & 0x1ffffc };
    for (int i = 0; i < 64; i++) if (x->saved[i].lrca == lrca) {
        if (!fresh && x->saved[i].head == x->c.head) x->c = x->saved[i];
        x->saved[i].lrca = 0;
    }
    x->arb = true; x->waits = false; x->from = qemu_clock_get_ns(QEMU_CLOCK_VIRTUAL) + 200000;
    s->jobs++;
}
static void els_reset(XeTest *s, XeEls *x)
{
    if (x->n || x->stuck) { s->resets++; XLOG("engine %#x: reset while it was at work", x->base); }
    x->load = x->stopped = x->stuck = x->waits = false; x->n = 0; x->wr = ELS_EVENTS - 1;
    memset(x->saved, 0, sizeof(x->saved)); memset(&x->c, 0, sizeof(x->c));
    s->reg[(x->base + 0x9c) / 4] = 0; s->reg[(x->base + 0xd0) / 4] = 0;
}
/* one command; false: nothing to do now */
static bool els_step(XeTest *s, XeEls *x)
{
    XeEng e = { .class = x->class, .inst = x->inst, .base = x->base };
    XePos *c = &x->c;
    uint64_t regs, next = 0;
    uint32_t d[1026], n, start = 0, size = 0, op;
    bool ring;

    if (x->load && (!x->n || x->arb)) {             /* a new queue takes over */
        uint32_t away = x->n ? els_id(x->port[0]) : ELS_IDLE;
        bool ran = x->n != 0;
        if (ran) els_leave(s, x);
        x->load = false;
        x->port[0] = x->sq[0]; x->port[1] = x->sq[1];
        x->n = (x->port[0] & 1) + (x->port[1] & 1);
        if (!(x->port[0] & 1)) { XERR("engine %#x: an empty queue", x->base); return false; }
        els_enter(s, x);
        els_event(s, x, els_id(x->port[0]), away, ran);
        return true;
    }
    if (!x->n) return false;
    regs = c->lrca + 4096;
    e.status = c->lrca; e.root = (uint64_t)xe_gr32(s, regs + 4 * 0x31) << 32 | xe_gr32(s, regs + 4 * 0x33);
    ring = c->depth == 0;
    if (ring) {
        uint32_t ctl = xe_gr32(s, regs + 4 * 11), tail = xe_gr32(s, regs + 4 * 7) & 0x1ffff8;
        start = xe_gr32(s, regs + 4 * 9); size = (ctl & 0x1ff000) + 4096;
        if (c->head == tail) {                      /* done */
            uint32_t away = els_id(x->port[0]);
            els_leave(s, x);
            x->n--; x->port[0] = x->port[1]; x->port[1] = 0;
            if (x->n) els_enter(s, x);
            els_event(s, x, x->n ? els_id(x->port[0]) : ELS_IDLE, away, false);
            return true;
        }
        if (!(ctl & 1) || c->head >= size || tail >= size) { XERR("engine %#x: ring control %#x, head %#x, tail %#x", x->base, ctl, c->head, tail); goto stuck; }
        d[0] = xe_gr32(s, start + c->head); n = xe_len(d[0]);
        for (uint32_t i = 1; i < n; i++) d[i] = xe_gr32(s, start + (c->head + i * 4) % size);
    } else {
        uint64_t at = c->at[c->depth - 1]; bool gg = c->gg[c->depth - 1];
        if (!xe_rw(s, &e, gg, at, d, 4, false)) goto stuck;
        n = xe_len(d[0]);
        if (n > 1 && !xe_rw(s, &e, gg, at + 4, d + 1, (n - 1) * 4, false)) goto stuck;
        if (d[0] >> 23 == 0x0a) { c->depth--; return true; }
    }
    op = d[0] >> 23;
    if (op == 0x08) x->arb = d[0] & 1;
    else if (op == 0x1c) {                          /* MI_SEMAPHORE_WAIT, of memory or a register */
        uint32_t v = 0, how = d[0] >> 12 & 7; uint64_t at = (d[2] & ~3u) | (uint64_t)d[3] << 32;
        if (d[0] & (1 << 16)) v = xe_cs_read(s, d[2]);
        else if (!xe_rw(s, &e, d[0] & (1 << 22), at, &v, 4, false)) goto stuck;
        if (!(how == 0 ? v > d[1] : how == 1 ? v >= d[1] : how == 2 ? v < d[1] : how == 3 ? v <= d[1] : how == 4 ? v == d[1] : v != d[1])) {
            if (!x->waits) { x->waits = true; s->stalls++; xe_raise_engine(s, x->class, x->inst, 1 << 11); }
            return false;
        }
        x->waits = false;
    } else if (!xe_exec(s, &e, d, n, &next)) { XERR("engine %#x: %s %08x", x->base, ring ? "ring" : "batch", d[0]); goto stuck; }
    if (op == 0x22) for (uint32_t i = 1; i + 1 < n; i += 2)     /* address caches dropped at once */
        if (d[i] == 0x4208 || d[i] == 0x4218 || d[i] == 0x4238 || d[i] == 0x4248 || d[i] == 0x4298) *xe_creg(s, d[i]) = 0;
    if (ring) c->head = (c->head + n * 4) % size; else c->at[c->depth - 1] += n * 4;
    if (op == 0x31) {
        int k = ring || ((d[0] & (1 << 22)) && c->depth < 4) ? c->depth++ : c->depth - 1;
        c->at[k] = next; c->gg[k] = !(d[0] & (1 << 8));
    }
    return true;
stuck:
    x->stuck = true;
    return false;
}
static void els_kick(XeTest *s, int64_t ns) { int64_t t = qemu_clock_get_ns(QEMU_CLOCK_VIRTUAL) + ns; if (!timer_pending(s->step) || timer_expire_time_ns(s->step) > t) timer_mod(s->step, t); }
static void els_work(void *p)
{
    XeTest *s = p;
    int64_t again = 0, now = qemu_clock_get_ns(QEMU_CLOCK_VIRTUAL);
    for (int i = 0; i < 5; i++) {
        XeEls *x = &s->els[i];
        int64_t next = 0;
        int k = 0;
        if (x->stopped || x->stuck) continue;
        if (x->n && x->from > now) next = x->from - now;
        else {
            while (k < 1500 && (!x->n || x->from <= now) && els_step(s, x)) k++;
            if (x->n || x->load) next = 20000;
        }
        if (next && (!again || next < again)) again = next;
    }
    if (again) els_kick(s, again);
}
static bool els_write(XeTest *s, uint32_t r, uint32_t v)
{
    for (int i = 0; i < 5; i++) {
        XeEls *x = &s->els[i];
        if (r == x->base + 0x3a0) { x->wr = v & 0xff; return true; }
        if (r == x->base + 0x550) {
            if (!(v & 1)) return true;
            for (int k = 0; k < 2; k++) x->sq[k] = s->reg[(x->base + 0x510) / 4 + 2 * k] | (uint64_t)s->reg[(x->base + 0x514) / 4 + 2 * k] << 32;
            x->load = true; els_kick(s, 5000);
            return true;
        }
        if (r == x->base + 0x9c) {                  /* stop the ring: it says that it is idle */
            uint32_t *m = &s->reg[r / 4];
            *m = (*m & ~(v >> 16)) | (v & (v >> 16) & 0xffff);
            x->stopped = *m & 0x100;
            if (x->stopped) *m |= 0x200; else { *m &= ~0x200u; els_kick(s, 5000); }
            return true;
        }
    }
    return false;
}

/* ---- the GuC ---- */

static void xe_g2h(XeTest *s, int gt, uint32_t fence, const uint32_t *m, int n)
{
    XeGuc *g = &s->guc[gt];
    uint32_t size = g->size[1] / 4, tail = xe_gr32(s, g->desc[1] + 4), head = xe_gr32(s, g->desc[1]);
    if (!g->ctb) { XERR("GT%d: a message for a closed buffer", gt); return; }
    if ((head + size - tail - 1) % size < n + 1) { XERR("GT%d: the host does not read its messages", gt); return; }
    xe_gw32(s, g->buf[1] + 4 * tail, fence << 16 | n); tail = (tail + 1) % size;
    for (int i = 0; i < n; i++) { xe_gw32(s, g->buf[1] + 4 * tail, m[i]); tail = (tail + 1) % size; }
    xe_gw32(s, g->desc[1] + 4, tail);
    xe_raise(s, 0, gt ? 24 : 25, 4, gt ? 16 : 0, 1 << 15);
}
static void xe_event(XeTest *s, int gt, uint32_t what, uint32_t a, uint32_t b, int n)
{
    uint32_t m[3] = { 1u << 31 | 1u << 28 | what, a, b };
    xe_g2h(s, gt, 0, m, n + 1);
}
static XeCtx *xe_ctx(XeTest *s, int gt, uint32_t id, bool new)
{
    XeCtx *free = NULL;
    for (int i = 0; i < 64; i++) {
        XeCtx *c = &s->guc[gt].ctx[i];
        if (c->used && c->id == id) return c;
        if (!c->used && !free) free = c;
    }
    if (!new) XERR("GT%d: context %u was never registered", gt, id);
    if (new && !free) XERR("too many contexts for the simulation");
    return new ? free : NULL;
}
static void xe_message(XeTest *s, int gt, uint32_t fence, uint32_t *m, int n)
{
    uint32_t what = m[0] & 0xffff, type = m[0] >> 28 & 7;
    XeCtx *c;
    if (s->verbose) XLOG("GT%d message %#x type %u (%d words: %#x %#x)", gt, what, type, n, n > 1 ? m[1] : 0, n > 2 ? m[2] : 0);
    switch (what) {
    case 0x4502:    /* register a context: flags, index, class, submit mask, .., lrca */
        c = xe_ctx(s, gt, m[2], true);
        if (c) *c = (XeCtx) { true, false, m[2], m[3], m[4], ((uint64_t)m[11] << 32 | m[10]) & 0xfffff000 };
        break;
    case 0x4503: c = xe_ctx(s, gt, m[1], false); if (c) c->used = false; xe_event(s, gt, 0x4600, m[1], 0, 1); break;
    case 0x1000: c = xe_ctx(s, gt, m[1], false); if (c && c->enabled) xe_run(s, gt, c); else if (c) XERR("context %u is not enabled", m[1]); break;
    case 0x1001: c = xe_ctx(s, gt, m[1], false); if (c) c->enabled = m[2]; xe_event(s, gt, 0x1002, m[1], m[2], 2); if (c && m[2]) xe_run(s, gt, c); break;
    case 0x7000: case 0x7002: xe_event(s, gt, 0x7001, m[1], 0, 1); break;
    case 0x3003: if ((m[1] >> 8 & 0xff) == 0 && n > 2) xe_gw32(s, m[2] + 4, 3); break;
    case 0x4000: s->reg[((gt ? MEDIA : 0) + 0xc1dc) / 4] |= 1; s->reg[((gt ? MEDIA : 0) + 0xd3b0) / 4] |= 0x80; break;
    default: break;
    }
    if (type == 0) { uint32_t r = 1u << 31 | 7u << 28; xe_g2h(s, gt, fence, &r, 1); }
}
static void xe_h2g(XeTest *s, int gt)
{
    XeGuc *g = &s->guc[gt];
    uint32_t size = g->size[0] / 4;
    while (g->ctb) {
        uint32_t head = xe_gr32(s, g->desc[0]), tail = xe_gr32(s, g->desc[0] + 4), h, m[256];
        if (head >= size || tail >= size) { XERR("GT%d: bad buffer pointers %u %u of %u", gt, head, tail, size); return; }
        if (head == tail) return;
        h = xe_gr32(s, g->buf[0] + 4 * head); head = (head + 1) % size;
        for (int i = 0; i < (h & 0xff); i++) { m[i] = xe_gr32(s, g->buf[0] + 4 * head); head = (head + 1) % size; }
        xe_gw32(s, g->desc[0], head);
        if (h >> 12 & 0xf) { XERR("GT%d: message format %#x", gt, h); return; }
        if (h & 0xff) xe_message(s, gt, h >> 16, m, h & 0xff);
    }
}
static const uint32_t xe_hwconfig[] = { 1, 1, 1, 2, 1, 4 };    /* key, length, value */
static bool xe_mailbox(XeTest *s, int gt)
{
    XeGuc *g = &s->guc[gt];
    uint32_t *f = &s->reg[(gt ? 0x190310 : 0x190240) / 4], what = f[0] & 0xffff, ans = 0;
    if (f[0] >> 31 || !what) return false;
    if (!g->running) { XERR("GT%d: a message for a GuC that does not run", gt); return true; }
    switch (what) {
    case 0x0508: {
        uint64_t v = f[2] | (uint64_t)f[3] << 32;
        switch (f[1] >> 16) {
        case 0x902: g->buf[0] = v; break;
        case 0x903: g->desc[0] = v; break;
        case 0x904: g->size[0] = v; break;
        case 0x905: g->buf[1] = v; break;
        case 0x906: g->desc[1] = v; break;
        case 0x907: g->size[1] = v; break;
        }
        ans = 1; break;
    }
    case 0x4509: g->ctb = f[1] & 1; XLOG("GT%d: command buffers %s (%u and %u bytes)", gt, g->ctb ? "open" : "closed", g->size[0], g->size[1]); break;
    case 0x4100: if (f[3]) xe_ggtt(s, f[1], (void *)xe_hwconfig, sizeof(xe_hwconfig), true); ans = sizeof(xe_hwconfig); break;
    case 0x4000: s->reg[((gt ? MEDIA : 0) + 0xc1dc) / 4] |= 1; s->reg[((gt ? MEDIA : 0) + 0xd3b0) / 4] |= 0x80; break;
    }
    if (s->verbose) XLOG("GT%d mailbox %#x %#x %#x", gt, what, f[1], f[2]);
    f[0] = 1u << 31 | 7u << 28 | ans;
    return true;
}
static void xe_work(void *p)
{
    XeTest *s = p;
    uint32_t k = s->kick;
    s->kick = 0;
    for (int gt = 0; gt < 2; gt++) if (k & (1 << gt)) { xe_mailbox(s, gt); xe_h2g(s, gt); }
}

/* ---- registers ---- */

static uint64_t xe_read(void *p, hwaddr at, unsigned n)
{
    XeTest *s = p;
    uint64_t v = 0;
    uint32_t r = at;
    if (at >= GGTT_AT) { memcpy(&v, (uint8_t *)s->reg + at, n); return v; }
    if (r >= MEDIA && r < MEDIA + 0x40000 && s->two_gts) r -= MEDIA;
    switch (r) {
    case 0xfd0: return 1;                       /* the steering semaphore is free */
    case 0x190018: case 0x19001c: return s->pend[(r - 0x190018) / 4];
    case 0x190060: case 0x190064: return s->identity[(r - 0x190060) / 4];
    case 0x190010: return (s->pend[0] ? 1 : 0) | (s->pend[1] ? 2 : 0) | (s->ver < 1210 && s->master ? 1u << 31 : 0);
    case 0x190008: return s->pend[0] | s->pend[1] ? 1 : 0;
    }
    if (s->ver == 1200) for (int i = 0; i < 5; i++) if (r == s->els[i].base + 0x234 || r == s->els[i].base + 0x238) {
        XeEls *x = &s->els[i];                  /* what runs: the halves of its descriptor */
        return !x->n ? 0 : r & 4 ? (uint32_t)x->port[0] : (uint32_t)(x->port[0] >> 32);
    }
    if (r < 0x200000 && ((r & 0xfff) == 0x358 || (r & 0xfff) == 0x3a8) && ((r & 0xff000) == 0x2000 || (r & 0xff000) == 0x22000)) return xe_now();
    memcpy(&v, (uint8_t *)s->reg + at, n);
    return v;
}
static void xe_guc_reset(XeTest *s, int gt)
{
    uint32_t off = gt ? MEDIA : 0;
    if (s->guc[gt].running) XLOG("GT%d: reset", gt);
    memset(&s->guc[gt], 0, sizeof(XeGuc));
    s->reg[(off + 0xc000) / 4] = 1;             /* in reset */
    s->reg[(off + 0xc1dc) / 4] = 0; s->reg[(off + 0xd3b0) / 4] = 0;
    s->reg[(off + 0xc050) / 4] = 0; s->reg[(off + 0xc340) / 4] = 0;
}
static void xe_write(void *p, hwaddr at, uint64_t v, unsigned n)
{
    XeTest *s = p;
    uint32_t r = at, off = 0; int gt = 0;
    if (at >= GGTT_AT) { memcpy((uint8_t *)s->reg + at, &v, n); return; }
    if (r >= MEDIA && r < MEDIA + 0x40000 && s->two_gts) { r -= MEDIA; off = MEDIA; gt = 1; }
    if (s->ver == 1200 && els_write(s, r, v)) return;
#define ACK(to) do { uint32_t *a = &s->reg[(off + (to)) / 4]; *a = (*a & ~(uint32_t)(v >> 16)) | (v & (v >> 16) & 0xffff); } while (0)
    switch (r) {
    case 0xd8c: return;                         /* read-only: the driver writes there to flush */
    case 0xced8 ... 0xcee4: case 0xcf04: s->reg[(off + r) / 4] = 0; return; /* address caches dropped at once */
    case 0xa188: ACK(0xdfc); if (!gt) ACK(0x130044); break;
    case 0xa278: ACK(0xd84); break;
    case 0xa540 ... 0xa55c: ACK(0xd50 + r - 0xa540); break;
    case 0xa560 ... 0xa56c: ACK(0xd70 + r - 0xa560); break;
    case 0xa618: ACK(0xdf8); break;
    case 0x20d0: case 0x220d0: case 0x1c00d0: case 0x1c40d0: case 0x1c80d0: case 0x1d00d0: case 0x1d40d0: case 0x1d80d0:
        ACK(r); if (s->reg[(off + r) / 4] & 1) s->reg[(off + r) / 4] |= 2; else s->reg[(off + r) / 4] &= ~2u; return;    /* ready for a reset */
    case 0x44408: case 0x44418: case 0x44428: case 0x44438: case 0x44448: case 0x44468: case 0x44478:
    case 0x444e8: case 0x444f8: case 0xc4008: case 0x16fe58: s->reg[r / 4] &= ~v; return;    /* written to clear */
    case 0xc050: case 0xc340: if (s->reg[(off + r) / 4] & 1) return; v |= 1; break;             /* write once */
    case 0x941c:
        if (v & 9) xe_guc_reset(s, gt);
        if (s->ver == 1200) {
            static const uint32_t bit[5] = { 1 << 1, 1 << 2, 1 << 5, 1 << 7, 1 << 13 };
            for (int i = 0; i < 5; i++) if (v & (1 | bit[i])) els_reset(s, &s->els[i]);
        }
        v = 0; break;
    case 0x138124: s->reg[0x138128 / 4] = (v & 0xff) == 0x7e ? 1 : 0; v = 0; break;    /* done at once, no error */
    case 0xc314:                                /* firmware goes to the GuC */
        if (v & 1) {
            uint64_t src = (s->reg[(off + 0xc300) / 4] | (uint64_t)(s->reg[(off + 0xc304) / 4] & 0xffff) << 32);
            uint32_t len = s->reg[(off + 0xc310) / 4], first;
            if (!xe_ggtt(s, src, &first, 4, false) || !xe_ggtt(s, src + len - 4, &first, 4, false)) XERR("GT%d: firmware at %#lx", gt, (unsigned long)src);
            XLOG("GT%d: %s of %u bytes copied", gt, v & 0x200 ? "HuC" : "GuC", len);
            if (!(v & 0x200)) { s->guc[gt].running = true; s->reg[(off + 0xc000) / 4] = 2u << 30 | 0xf0 << 8 | 0x76 << 1; }
            v &= ~1ull;
        }
        break;
    case 0x1901f0: case 0x190304: s->kick |= r == 0x190304 ? 2 : 1; if (!timer_pending(s->work)) timer_mod(s->work, qemu_clock_get_ns(QEMU_CLOCK_VIRTUAL) + 20000); return;
    case 0x190018: case 0x19001c: s->pend[(r - 0x190018) / 4] &= ~v; return;
    case 0x190070: case 0x190074: { int b = (r - 0x190070) / 4; if (v) { int bit = ctz32(v); s->identity[b] = s->intr[b][bit]; s->intr[b][bit] = 0; } return; }
    case 0x190060: case 0x190064: s->identity[(r - 0x190060) / 4] = 0; return;
    case 0x190010: if (s->ver < 1210) { s->master = v >> 31; xe_irq_update(s); } return;
    case 0x190008: if (v == 0 || v >> 31) { s->master = v >> 31; xe_irq_update(s); } return;
    }
    memcpy((uint8_t *)s->reg + at, &v, n);
}
static const MemoryRegionOps xe_ops = { .read = xe_read, .write = xe_write, .endianness = DEVICE_LITTLE_ENDIAN, .valid = { 1, 8 }, .impl = { 1, 8 } };

/* the first 256 MiB of the GGTT, for the processor (what older chips have) */
static uint64_t xe_aread(void *p, hwaddr at, unsigned n) { uint64_t v = 0; xe_ggtt(p, at, &v, n, false); return v; }
static void xe_awrite(void *p, hwaddr at, uint64_t v, unsigned n) { xe_ggtt(p, at, &v, n, true); }
static const MemoryRegionOps xe_aops = { .read = xe_aread, .write = xe_awrite, .endianness = DEVICE_LITTLE_ENDIAN, .valid = { 1, 8 }, .impl = { 1, 8 } };

static void xe_realize(PCIDevice *d, Error **errp)
{
    XeTest *s = XE_TEST(d);
    uint32_t gfx = 0, media = 0;
    switch (s->id >> 8) {
    case 0x64: s->ver = 2004; gfx = 20 << 22 | 4 << 14 | 4; media = 20 << 22 | 4; break;
    case 0xb0: s->ver = 3000; gfx = 30 << 22 | 4; media = 30 << 22 | 4; break;
    case 0xe2: s->ver = 2001; gfx = 20 << 22 | 1 << 14 | 4; media = 13 << 22 | 1 << 14 | 4; if (!s->vram_size) s->vram_size = GiB; break;
    default: s->ver = 1200; break;
    }
    s->two_gts = s->ver >= 1300;
    pci_set_word(d->config + PCI_DEVICE_ID, s->id);
    pci_set_word(d->config + PCI_COMMAND, PCI_COMMAND_MEMORY);
    if (!s->two_gts) pci_set_word(d->config + 0x50, 3 << 6);     /* 8 MiB of GGTT */
    if (pci_pm_init(d, 0xd0, errp) < 0) return;                  /* D3hot: its registers do not answer */
    pci_set_word(d->config + 0xd0 + PCI_PM_PMC, 3);
    pci_set_word(d->wmask + 0xd0 + PCI_PM_CTRL, PCI_PM_CTRL_STATE_MASK);
    s->reg = g_malloc0(MMIO_SIZE);
    s->reg[0xd8c / 4] = gfx; s->reg[(MEDIA + 0xd8c) / 4] = media;
    static const uint32_t rings[] = { 0x2000, 0x22000, 0x1a000, 0x1c000, 0x1e000, 0x26000, 0x1c0000, 0x1c4000, 0x1d0000, 0x1d4000, 0x1c8000, 0x1d8000, 0x11a000, 0x3ee000 };
    for (int i = 0; i < ARRAY_SIZE(rings); i++) for (int m = 0; m <= MEDIA; m += MEDIA)
        s->reg[(m + rings[i] + 0x54) / 4] = 5000;   /* the time until an idle engine powers down */
    s->reg[0x101010 / 4] = 1 << 7;              /* the card's memory is ready */
    s->reg[0x138000 / 4] = 24 << 16 | 144; s->reg[0x138020 / 4] = 24 << 16 | 90;
    s->reg[0x138008 / 4] = s->reg[0x13800c / 4] = s->reg[0x138028 / 4] = s->reg[0x13802c / 4] = 72;                /* clocks: 400 to 2400 MHz, media 1500 */
    s->reg[0x9118 / 4] = 0xf000f; s->reg[0x9114 / 4] = 1 << 16; s->reg[0x9134 / 4] = 0xff;     /* L3, one compute engine, EUs */
    s->reg[0x913c / 4] = 0xff; s->reg[0x9144 / 4] = 0xff;                                       /* 8 shader cores */
    s->reg[0x9140 / 4] = s->two_gts ? 1 << 16 | 1 : 0xfffffffe & ~(1 << 16); s->reg[(MEDIA + 0x9140) / 4] = 1 << 16 | 1;
    if (s->ver == 1200) {                       /* here the fuses say what is missing, but for slice and subslices */
        s->reg[0x9118 / 4] = 0; s->reg[0x9134 / 4] = 0; s->reg[0x9138 / 4] = 1; s->reg[0x913c / 4] = 0x3f;
        pci_set_byte(d->config + PCI_REVISION_ID, 1);
    }
    s->local = s->vram_size ? s->vram_size : s->two_gts ? 256 * MiB : 0;
    if (!s->vram_size) s->reg[0x108040 / 4] = 4 << 8 | 3 << 6;    /* 128 MiB stolen, 8 MiB of GGTT */
    if (s->vram_size) {
        uint64_t gsm = s->vram_size - 16 * MiB, ccs = (gsm - s->vram_size / 512) & ~0xffffull;
        s->reg[0x4900 / 4] = (s->vram_size / GiB) << 8;
        s->reg[0x1080c0 / 4] = gsm - 64 * MiB; s->reg[0x108100 / 4] = gsm; s->reg[0x108104 / 4] = gsm >> 32;
        s->reg[0x8800 / 4] = ccs >> 6 & ~63u; s->reg[0x8804 / 4] = 0;
        s->reg[0x9110 / 4] = 0;
    }
    xe_guc_reset(s, 0); xe_guc_reset(s, 1);
    memory_region_init_io(&s->mmio, OBJECT(s), &xe_ops, s, "xe-mmio", MMIO_SIZE);
    pci_register_bar(d, 0, PCI_BASE_ADDRESS_SPACE_MEMORY | PCI_BASE_ADDRESS_MEM_TYPE_64, &s->mmio);
    if (s->local) {
        memory_region_init_ram(&s->vram, OBJECT(s), "xe-vram", s->local, errp);
        s->vptr = memory_region_get_ram_ptr(&s->vram);
        pci_register_bar(d, 2, PCI_BASE_ADDRESS_SPACE_MEMORY | PCI_BASE_ADDRESS_MEM_TYPE_64 | PCI_BASE_ADDRESS_MEM_PREFETCH, &s->vram);
    }
    if (s->ver == 1200) {
        memory_region_init_io(&s->aperture, OBJECT(s), &xe_aops, s, "xe-aperture", 256 * MiB);
        pci_register_bar(d, 2, PCI_BASE_ADDRESS_SPACE_MEMORY | PCI_BASE_ADDRESS_MEM_TYPE_64 | PCI_BASE_ADDRESS_MEM_PREFETCH, &s->aperture);
    }
    if (msi_init(d, 0, 1, true, false, errp)) return;
    s->work = timer_new_ns(QEMU_CLOCK_VIRTUAL, xe_work, s);
    s->step = timer_new_ns(QEMU_CLOCK_VIRTUAL, els_work, s);
    for (int i = 0; i < 5; i++) s->els[i] = (XeEls) { .base = els_engines[i].base, .class = els_engines[i].class, .inst = els_engines[i].inst, .wr = ELS_EVENTS - 1 };
    XLOG("%04x, graphics %d.%02d", s->id, s->ver / 100, s->ver % 100);
}
static void xe_exit(PCIDevice *d) { XeTest *s = XE_TEST(d); XLOG("%lu jobs, %lu words of commands", (unsigned long)s->jobs, (unsigned long)s->dwords);
    if (s->switches) XLOG("execlists: %lu events, %lu batches interrupted, %lu waits, %lu resets of busy engines", (unsigned long)s->switches, (unsigned long)s->interrupted, (unsigned long)s->stalls, (unsigned long)s->resets);
    timer_free(s->work); timer_free(s->step); }

static const Property xe_props[] = {
    DEFINE_PROP_UINT32("devid", XeTest, id, 0x64a0),
    DEFINE_PROP_SIZE("vram", XeTest, vram_size, 0),
    DEFINE_PROP_BOOL("verbose", XeTest, verbose, false),
};
static void xe_class(ObjectClass *c, const void *data)
{
    PCIDeviceClass *k = PCI_DEVICE_CLASS(c);
    k->realize = xe_realize; k->exit = xe_exit;
    k->vendor_id = 0x8086; k->device_id = 0x64a0; k->class_id = PCI_CLASS_DISPLAY_OTHER;
    device_class_set_props(DEVICE_CLASS(c), xe_props);
}
static const TypeInfo xe_type = {
    .name = TYPE_XE_TEST, .parent = TYPE_PCI_DEVICE, .instance_size = sizeof(XeTest), .class_init = xe_class,
    .interfaces = (const InterfaceInfo[]) { { INTERFACE_CONVENTIONAL_PCI_DEVICE }, { } },
};
static void xe_register(void) { type_register_static(&xe_type); }
type_init(xe_register)
