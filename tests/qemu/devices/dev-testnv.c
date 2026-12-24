/*
 * nvidia-test: an NVIDIA graphics card of the Kepler family (GK107) as far as
 * its driver can see it without shaders, for the tests of FreeTNU's nouveau.
 *
 * Goes into hw/misc (system_ss.add(files('dev-testnv.c')) in meson.build).
 * Simulated: the register file, a video BIOS made here (one HDMI connector),
 * the timer, the window into the card's memory, the page tables behind the
 * two memory BARs, the interrupt tree and its MSI, channels (run lists, the
 * semaphores and interrupts of the host, the copy engine), I2C to a monitor
 * with an EDID, the display channels (core, base, cursor) with the supervisor's
 * three steps, vertical blanks and a picture in QEMU's window. The graphics
 * engine is absent: its registers read as zero.
 *
 * -device nvidia-test[,verbose=on]
 *
 * What the driver does wrong is reported on standard error as "nv: ERROR".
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
#include "hw/i2c/bitbang_i2c.h"
#include "hw/display/i2c-ddc.h"
#include "system/dma.h"
#include "system/memory.h"
#include "ui/console.h"
#include "ui/pixel_ops.h"

#define TYPE_NVT "nvidia-test"
OBJECT_DECLARE_SIMPLE_TYPE(Nvt, NVT)

#define NLOG(...) do { fprintf(stderr, "nv: " __VA_ARGS__); fputc('\n', stderr); } while (0)
#define NERR(...) NLOG("ERROR: " __VA_ARGS__)
#define VLOG(...) do { if (s->verbose) NLOG(__VA_ARGS__); } while (0)

#define VRAM     (512ull * MiB)
#define CHANS    4096
#define HEADS    2
#define DCHANS   17

struct Nvt {
    PCIDevice pci;
    MemoryRegion regs, bar1, bar2, io;
    uint32_t *r;                    /* 16 MiB of registers */
    uint8_t *v;                     /* the card's memory */
    uint8_t rom[0x10000];
    bool verbose, level;
    uint8_t runs[CHANS];            /* the channel is on a run list */
    uint32_t mth[CHANS][8][0x400];  /* what its subchannels were told */
    bitbang_i2c_interface i2c;
    I2CBus *ddc;
    QEMUTimer *vblank, *work;
    uint32_t disp[DCHANS][0x400];   /* the display channels: methods as written */
    uint32_t asy[0x400];            /* the core channel's, when its last update began */
    uint32_t core[0x400];           /* and when one was done */
    uint32_t base[HEADS][0x400];
    int super;                      /* the supervisor's step that runs, 0: none */
    QemuConsole *con;
    unsigned frames, copies, fences, flips, modesets;
};
#define R(a) s->r[(a) >> 2]

/* ---- the video BIOS ---- */
static void w16(uint8_t *p, uint32_t v) { stw_le_p(p, v); }
static void w32(uint8_t *p, uint32_t v) { stl_le_p(p, v); }
static void bios(Nvt *s)
{
    uint8_t *b = s->rom, sum = 0;
    int size = 0x8000;

    w16(b, 0xaa55); b[2] = size / 512;
    w16(b + 0x18, 0x40);                        /* PCI data structure */
    w16(b + 0x36, 0x200);                       /* DCB */
    memcpy(b + 0x40, "PCIR", 4); w16(b + 0x44, 0x10de); w16(b + 0x46, 0x0fc6);
    w16(b + 0x4a, 0x18); b[0x4c] = 3; b[0x4f] = 3; w16(b + 0x50, size / 512); b[0x55] = 0x80;
    /* BIT: its header, then entries of 6 bytes */
    memcpy(b + 0x100, "\xff\xb8""BIT\0", 6); b[0x107] = 1; b[0x108] = 12; b[0x109] = 6; b[0x10a] = 5;
    b[0x10c] = 'i'; b[0x10d] = 2; w16(b + 0x10e, 32); w16(b + 0x110, 0x140);
    b[0x112] = 'C'; b[0x113] = 1; w16(b + 0x114, 10); w16(b + 0x116, 0x170);
    b[0x118] = 'P'; b[0x119] = 2; w16(b + 0x11a, 8); w16(b + 0x11c, 0x150);
    b[0x11e] = 'M'; b[0x11f] = 2; w16(b + 0x120, 13); w16(b + 0x122, 0x160);
    b[0x124] = 'I'; b[0x125] = 1; w16(b + 0x126, 28); w16(b + 0x128, 0x280);    /* start scripts: none */
    w32(b + 0x154, 0x1d0); b[0x1d0] = 0x11; b[0x1d1] = 0x15;                    /* memory timings: a table without entries */
    w16(b + 0x163, 0x1f0); b[0x1f0] = 0x10; b[0x1f1] = 7; b[0x1f2] = 2; b[0x1f3] = 1; b[0x1f7] = 0x02;    /* the memory is DDR3 */
    w32(b + 0x140, 0x80070000);                 /* version 80.07.. */
    w16(b + 0x178, 0x180);                      /* the PLL table, 4.0 */
    b[0x180] = 0x40; b[0x181] = 4; b[0x182] = 11; b[0x183] = 3;
    static const struct { uint8_t type; uint32_t reg; } pll[] = { { 0x0c, 0x132020 }, { 0x04, 0x132000 }, { 0x80, 0x614000 } };
    for (int i = 0; i < 3; i++) { uint8_t *p = b + 0x184 + 11 * i; p[0] = pll[i].type; w16(p + 1, 0x1c0); w32(p + 3, pll[i].reg); w32(p + 7, 27000); }
    w16(b + 0x1c0, 600); w16(b + 0x1c2, 1600);  /* limits, MHz */
    w16(b + 0x1c4, 25); w16(b + 0x1c6, 50);
    b[0x1c8] = 1; b[0x1c9] = 8; b[0x1ca] = 8; b[0x1cb] = 255; b[0x1cc] = 1; b[0x1cd] = 63;
    /* DCB 4.0: one TMDS output on SOR 0, link A, I2C 0, connector 0, both heads */
    b[0x200] = 0x40; b[0x201] = 0x1b; b[0x202] = 2; b[0x203] = 8; w16(b + 0x204, 0x240); w32(b + 0x206, 0x4edcbdcb); w16(b + 0x214, 0x260);
    w32(b + 0x21b, 0x01000302); w32(b + 0x21f, 0x00000010); w32(b + 0x223, 0x0000000e);
    b[0x240] = 0x40; b[0x241] = 5; b[0x242] = 1; b[0x243] = 4; b[0x245] = 0; b[0x248] = 5;
    b[0x260] = 0x40; b[0x261] = 5; b[0x262] = 1; b[0x263] = 4; b[0x265] = 0x61;
    for (int i = 0; i < size; i++) sum += b[i];
    b[size - 1] = -sum;
}

/* ---- memory ---- */
static bool phys(Nvt *s, uint64_t a, int target, void *p, unsigned n, bool wr)
{
    if (target == 0) {
        if (a + n > VRAM) return false;
        if (wr) memcpy(s->v + a, p, n); else memcpy(p, s->v + a, n);
        return true;
    }
    return (wr ? pci_dma_write(&s->pci, a, p, n) : pci_dma_read(&s->pci, a, p, n)) == MEMTX_OK;
}
static uint32_t v32(Nvt *s, uint64_t a) { return a + 4 <= VRAM ? ldl_le_p(s->v + a) : 0xffffffff; }
static uint64_t v64(Nvt *s, uint64_t a) { return v32(s, a) | (uint64_t)v32(s, a + 4) << 32; }

/* the page tables of the instance block at `inst`: directory of 128 MiB each, tables of 4 KiB and of 128 KiB pages */
static bool walk(Nvt *s, uint64_t inst, uint64_t va, uint64_t *pa, int *target)
{
    uint64_t pgd = v64(s, inst + 0x200), limit = v64(s, inst + 0x208), pde, e = 0;
    static const int tgt[4] = { -1, 0, 2, 3 };

    if (va > (limit | 0xfff)) return false;
    pde = v64(s, (pgd & 0xfffffff000ull) + (va >> 27) * 8);
    for (int small = 1; small >= 0; small--) {
        uint32_t w = small ? pde >> 32 : pde;
        int t = w & 3, shift = small ? 12 : 17;
        uint64_t at = (uint64_t)(w & 0xfffffff0) << 8, idx = (va & 0x7ffffff) >> shift;
        uint8_t raw[8];
        if (tgt[t] < 0) continue;
        if (!phys(s, at + idx * 8, tgt[t], raw, 8, false)) continue;
        e = ldq_le_p(raw);
        if (!(e & 1)) continue;
        *pa = ((e & 0xfffffff0) << 8) + (va & ((1ull << shift) - 1));
        *target = (e >> 33) & 3;
        return true;
    }
    return false;
}
static bool virt(Nvt *s, uint64_t inst, uint64_t va, void *p, unsigned n, bool wr)
{
    while (n) {
        unsigned k = MIN(n, 0x1000 - (va & 0xfff));
        uint64_t pa; int t;
        if (!walk(s, inst, va, &pa, &t) || !phys(s, pa, t, p, k, wr)) return false;
        p = (uint8_t *)p + k; va += k; n -= k;
    }
    return true;
}

/* ---- interrupts ---- */
static uint32_t pending(Nvt *s)
{
    uint32_t p = 0, d = 0;

    if (R(0x25a4)) R(0x2100) |= 0x80000000; else R(0x2100) &= ~0x80000000u;
    if (R(0x2a00)) R(0x2100) |= 0x40000000; else R(0x2100) &= ~0x40000000u;
    if (R(0x2100) & R(0x2140)) p |= 0x100;
    if (R(0x9100) & R(0x9140)) p |= 0x100000;
    if (R(0x61008c) & R(0x610090)) d |= 1;
    if (R(0x61009c) & R(0x6100a0)) d |= 2;
    if (R(0x6100ac) & R(0x6100b0)) d |= 0x100000;
    for (int h = 0; h < HEADS; h++) if (R(0x6100bc + h * 0x800) & R(0x6100c0 + h * 0x800)) d |= 0x1000000 << h;
    R(0x610088) = d;
    if (d) p |= 0x4000000;
    return p;
}
static void irq(Nvt *s, bool again)
{
    R(0x100) = pending(s);
    bool on = (R(0x100) & (R(0x640) | R(0x644))) && (R(0x140) & 1);
    if (msi_enabled(&s->pci)) {
        if (on && (!s->level || again)) {
            static int64_t since; static unsigned n; int64_t now = qemu_clock_get_ms(QEMU_CLOCK_VIRTUAL);
            msi_notify(&s->pci, 0);
            if (now - since > 1000) { if (n > 20000) NERR("%u interrupts in a second: %08x (fifo %08x, runs %08x, display %08x)", n, R(0x100), R(0x2100), R(0x2a00), R(0x610088)); since = now; n = 0; }
            n++;
        }
    }
    else pci_set_irq(&s->pci, on);
    s->level = on;
}

/* ---- channels ---- */
static uint64_t inst_of(Nvt *s, int ch) { return (uint64_t)(R(0x800000 + ch * 8) & 0x0fffffff) << 12; }

static void copy(Nvt *s, int ch, uint32_t *m, uint32_t how)
{
    uint64_t in = (uint64_t)(m[0x400 / 4] & 0xff) << 32 | m[0x404 / 4], out = (uint64_t)(m[0x408 / 4] & 0xff) << 32 | m[0x40c / 4], inst = inst_of(s, ch);
    uint32_t pi = m[0x410 / 4], po = m[0x414 / 4], len = m[0x418 / 4], n = how & 0x200 ? m[0x41c / 4] : 1;
    g_autofree uint8_t *line = g_malloc(len + 1);

    if ((how & 0x180) != 0x180) NERR("copy with a tiled surface (%08x)", how);
    for (uint32_t i = 0; i < n; i++)
        if (!virt(s, inst, in + (uint64_t)i * pi, line, len, false) || !virt(s, inst, out + (uint64_t)i * po, line, len, true)) {
            NERR("channel %d: copy line %u of %u, %llx to %llx: not mapped", ch, i, n, (unsigned long long)in + i * pi, (unsigned long long)out + i * po);
            return;
        }
    if (how & 0x18) { uint32_t w = cpu_to_le32(m[0x248 / 4]); virt(s, inst, (uint64_t)m[0x240 / 4] << 32 | m[0x244 / 4], &w, 4, true); }
    s->copies++;
}
static void method(Nvt *s, int ch, int sub, uint32_t mt, uint32_t v)
{
    uint32_t *m = s->mth[ch][sub];

    m[mt / 4] = v;
    if (mt < 0x100 && mt >= 4) {
        m = s->mth[ch][0]; m[mt / 4] = v;
        if (mt == 0x1c) {
            uint64_t a = (uint64_t)(m[4] & 0xff) << 32 | m[5];
            uint32_t w[4] = { cpu_to_le32(m[6]) }, op = v & 0xf;
            if (op == 2) {
                stq_le_p(&w[2], qemu_clock_get_ns(QEMU_CLOCK_VIRTUAL));
                if (!virt(s, inst_of(s, ch), a, w, v & 0x1000000 ? 4 : 16, true)) NERR("channel %d: semaphore at %llx not mapped", ch, (unsigned long long)a);
                s->fences++;
            } else if (op == 1 || op == 4) {    /* all channels run to their end at once: what is waited for has happened */
                if (!virt(s, inst_of(s, ch), a, w, 4, false)) NERR("channel %d: semaphore at %llx not mapped", ch, (unsigned long long)a);
                else if (op == 4 ? (int32_t)(le32_to_cpu(w[0]) - m[6]) < 0 : le32_to_cpu(w[0]) != m[6]) NERR("channel %d waits for %u, there is %u", ch, m[6], le32_to_cpu(w[0]));
            } else NERR("channel %d: semaphore operation %08x", ch, v);
        } else if (mt == 0x20) { R(0x25a4) |= 1; R(0x25a8) |= 1; }
        return;
    }
    if ((s->mth[ch][sub][0] & 0xffff) == 0xa0b5 && mt == 0x300) copy(s, ch, m, v);
}
static void run(Nvt *s, int ch)
{
    uint64_t inst = inst_of(s, ch), userd, gp;
    uint32_t get, put, n;

    if (!s->runs[ch] || !(R(0x800000 + ch * 8) & 0x80000000) || !(R(0x800004 + ch * 8) & 1)) return;
    userd = v64(s, inst + 8) & 0xfffffffe00ull;
    gp = v32(s, inst + 0x48) | (uint64_t)(v32(s, inst + 0x4c) & 0xff) << 32; n = 1u << (v32(s, inst + 0x4c) >> 16 & 0x1f);
    get = v32(s, userd + 0x88); put = v32(s, userd + 0x8c);
    if (put >= n) { NERR("channel %d: GP_PUT %u of %u", ch, put, n); return; }
    for (; get != put; get = (get + 1) % n) {
        uint64_t e, at; uint32_t len;
        if (!virt(s, inst, gp + get * 8, &e, 8, false)) { NERR("channel %d: ring at %llx not mapped", ch, (unsigned long long)gp); return; }
        e = le64_to_cpu(e); at = e & 0xfffffffffcull; len = e >> 42 & 0x1fffff;
        g_autofree uint32_t *w = g_new(uint32_t, len + 1);
        if (!virt(s, inst, at, w, len * 4, false)) { NERR("channel %d: commands at %llx not mapped", ch, (unsigned long long)at); return; }
        for (uint32_t i = 0; i < len; ) {
            uint32_t h = le32_to_cpu(w[i++]), op = h >> 29, cnt = h >> 16 & 0x1fff, sub = h >> 13 & 7, mt = (h & 0xfff) << 2;
            if (!h) continue;
            if (op == 4) { method(s, ch, sub, mt, cnt); continue; }
            if ((op != 1 && op != 3 && op != 5) || i + cnt > len) { NERR("channel %d: command %08x at %llx", ch, h, (unsigned long long)at + i * 4 - 4); break; }
            for (uint32_t k = 0; k < cnt; k++) { method(s, ch, sub, mt, le32_to_cpu(w[i++])); if (op == 1 || (op == 5 && !k)) mt += 4; }
        }
        w32(s->v + userd + 0x58, at + len * 4); w32(s->v + userd + 0x5c, (at + len * 4) >> 32);
        w32(s->v + userd + 0x44, at + len * 4); w32(s->v + userd + 0x60, (at + len * 4) >> 32);
    }
    w32(s->v + userd + 0x88, get);
    irq(s, false);
}
static void runlist(Nvt *s, uint32_t v)
{
    uint64_t at = (uint64_t)(R(0x2270) & 0x0fffffff) << 12;
    int t = R(0x2270) >> 28 & 3, n = v & 0xfffff, rl = v >> 20 & 0xf;

    for (int i = 0; i < CHANS; i++) if (s->runs[i] == rl + 1) s->runs[i] = 0;
    for (int i = 0; i < n; i++) {
        uint32_t e[2];
        if (!phys(s, at + i * 8, t, e, 8, false)) { NERR("run list %d at %llx", rl, (unsigned long long)at); break; }
        if (le32_to_cpu(e[0]) < CHANS) s->runs[le32_to_cpu(e[0])] = rl + 1;
    }
    VLOG("run list %d: %d channels", rl, n);
    R(0x2284 + rl * 8) &= ~0x100000u;
    R(0x2a00) |= 1 << rl;
    for (int i = 0; i < CHANS; i++) if (s->runs[i] == rl + 1) run(s, i);
}

/* ---- the display ---- */
/* a DMA object by the handle the driver gave it: the card's memory it stands for */
static bool object(Nvt *s, int ch, uint32_t handle, uint64_t *at)
{
    uint64_t inst = (uint64_t)(R(0x610010) & ~0xffu) << 8;

    for (int i = 0; i < 512; i++) {
        uint32_t c = v32(s, inst + i * 8 + 4), o;
        if (v32(s, inst + i * 8) != handle || !(c & 1) || c >> 27 != ch) continue;
        o = (c >> 9 & 0x3ffff);
        *at = (uint64_t)v32(s, inst + o + 4) << 8;
        return true;
    }
    NERR("display channel %d: no object %08x", ch, handle);
    return false;
}
static void notify(Nvt *s, int ch, uint32_t ctl, uint32_t handle, uint32_t what)
{
    uint64_t at;
    if (!handle || !object(s, ch, handle, &at)) return;
    at += (ctl & 0xffc);
    VLOG("display channel %d: notify at %llx (%x)", ch, (unsigned long long)at, ctl);
    if (at + 0x60 < VRAM) w32(s->v + at + (ch ? 0 : what >> 8), what & 0xff ? (ch ? 0x40000000 : v32(s, at + (what >> 8)) | 1) : 0);
}
static void core_done(Nvt *s)
{
    uint32_t *c = s->asy;
    memcpy(s->core, c, sizeof(s->core));
    for (int i = 0x80 / 4; i < 0x400; i++) R(0x640000 + i * 4) = s->core[i];
    if (c[0x84 / 4] & 0x80000000) notify(s, 0, c[0x84 / 4], c[0x88 / 4], 1);
}
static void drain(Nvt *s, int ch);
/* a new mode: the driver sets clocks and outputs in three steps */
static void super(Nvt *s, int step)
{
    s->super = step;
    VLOG("supervisor %d at %lld ms", step, (long long)(qemu_clock_get_ms(QEMU_CLOCK_VIRTUAL)));
    if (!step) { s->modesets++; core_done(s); drain(s, 0); return; }
    for (int h = 0; h < HEADS; h++) R(0x6101d4 + h * 0x800) = 0x11000;
    R(0x6100ac) |= 1 << (step - 1);
}
static void dmethod(Nvt *s, int ch, uint32_t mt, uint32_t v)
{
    uint32_t *c = s->disp[ch];

    c[mt / 4] = v;
    if (ch == 0) {
        if (mt == 0x8c && (c[0x84 / 4] & 0x80000000)) {         /* GET_CAPABILITIES: 4 SORs that can do TMDS at 340 MHz */
            uint64_t at;
            if (object(s, 0, c[0x88 / 4], &at)) { at += c[0x84 / 4] & 0xffc; w32(s->v + at + 0x54, 0x0f0f0f0f); w32(s->v + at + 0x10, 1); w32(s->v + at + 4, 1); }
        }
        if (mt != 0x80) return;
        bool mode = false;
        for (int h = 0; h < HEADS; h++) for (int i = 0x414; i <= 0x450; i += 4) if ((i <= 0x420 || i == 0x450) && c[(i + h * 0x300) / 4] != s->core[(i + h * 0x300) / 4]) mode = true;
        for (int i = 0; i < 4; i++) if (c[(0x200 + i * 0x20) / 4] != s->core[(0x200 + i * 0x20) / 4]) mode = true;
        for (int i = 0x80 / 4; i < 0x400; i++) R(0x660000 + i * 4) = c[i];
        memcpy(s->asy, c, sizeof(s->asy));
        if (mode) super(s, 1); else core_done(s);
    } else if (ch >= 1 && ch <= HEADS && mt == 0x80) {
        memcpy(s->base[ch - 1], c, sizeof(s->base[0]));
        s->flips++;
        if (c[0xa4 / 4]) notify(s, ch, c[0xa0 / 4], c[0xa4 / 4], 1);
        if (c[0x94 / 4]) { uint64_t at; if (object(s, ch, c[0x94 / 4], &at)) w32(s->v + at + (c[0x88 / 4] & 0xffc), c[0x90 / 4]); }
        R(0x61008c) |= 1 << ch;
    }
}
static void drain(Nvt *s, int ch)
{
    uint32_t base = 0x640000 + ch * 0x1000, push = R(0x610494 + ch * 0x10), get = R(base + 4);
    uint64_t at = (uint64_t)(push & 0x0ffffffc) << 8;
    static const int tgt[4] = { -1, 0, 2, 3 };
    int t = tgt[push & 3], budget = 4096;

    if (!(R(0x610490 + ch * 0x10) & 1) || t < 0) return;
    while (get != R(base) && budget-- && !(ch == 0 && s->super)) {
        uint32_t h, d;
        if (!phys(s, at + get, t, &h, 4, false)) { NERR("display channel %d: commands at %llx (%d, %08x, get %x put %x)", ch, (unsigned long long)at + get, t, push, get, R(base)); break; }
        h = le32_to_cpu(h); get += 4;
        if (h >> 29 == 1) { get = h & 0xffc; continue; }
        uint32_t n = h >> 18 & 0x3ff, mt = h & 0xffc;
        if (h >> 29) { NERR("display channel %d: command %08x", ch, h); break; }
        /* the position is told before the last method runs, which may start a new mode */
        for (uint32_t i = 0; i < n; i++, mt += 4) { phys(s, at + get, t, &d, 4, false); get += 4; if (i == n - 1) R(base + 4) = get; dmethod(s, ch, mt & 0xffc, le32_to_cpu(d)); }
    }
    R(base + 4) = get;
}
static void vblank(void *op)
{
    Nvt *s = op;
    for (int h = 0; h < HEADS; h++) if (s->core[(0x414 + h * 0x300) / 4]) R(0x6100bc + h * 0x800) |= 1;
    irq(s, false);
    timer_mod(s->vblank, qemu_clock_get_ns(QEMU_CLOCK_VIRTUAL) + 16666667);
}
static bool picture(void *op)
{
    Nvt *s = op;
    DisplaySurface *f;
    uint64_t at = 0;
    int h, w, ht;

    for (h = 0; h < HEADS && !s->core[(0x414 + h * 0x300) / 4]; h++);
    if (h == HEADS) return true;
    uint32_t *c = s->core + h * 0xc0, *b = s->base[h], iso, off, size, sto, par;
    if (b[0xc0 / 4]) { iso = b[0xc0 / 4]; off = b[0x400 / 4]; size = b[0x408 / 4]; sto = b[0x40c / 4]; par = b[0x410 / 4]; }
    else { iso = c[0x474 / 4]; off = c[0x460 / 4]; size = c[0x468 / 4]; sto = c[0x46c / 4]; par = c[0x470 / 4]; }
    w = c[0x4b8 / 4] & 0x7fff; ht = c[0x4b8 / 4] >> 16 & 0x7fff;
    if (!w || !ht) { w = size & 0xffff; ht = size >> 16; }
    if (!w || !ht) return true;
    f = qemu_console_surface(s->con);
    if (surface_width(f) != w || surface_height(f) != ht) { qemu_console_resize(s->con, w, ht); f = qemu_console_surface(s->con); NLOG("picture %dx%d", w, ht); }
    if (!iso || !object(s, iso == b[0xc0 / 4] ? 1 + h : 0, iso, &at)) { memset(surface_data(f), 0, (size_t)surface_stride(f) * ht); qemu_console_update_full(s->con); return true; }
    at += (uint64_t)off << 8;
    uint32_t pitch = (sto >> 8 & 0xfff) << 8, fmt = par >> 8 & 0xff;
    if (!(sto & 0x1000000) && !(sto & 0x100000)) { static bool said; if (!said) NERR("tiled picture (%08x)", sto); said = true; }
    for (int y = 0; y < ht; y++) {
        uint32_t *o = (uint32_t *)(surface_data(f) + (size_t)surface_stride(f) * y);
        uint64_t l = at + (uint64_t)pitch * y;
        if (l + w * 4ull > VRAM) break;
        for (int x = 0; x < w; x++) {
            if (fmt == 0xe8) { uint16_t p = lduw_le_p(s->v + l + x * 2); o[x] = rgb_to_pixel32((p >> 11) << 3, (p >> 5 & 63) << 2, (p & 31) << 3); }
            else o[x] = ldl_le_p(s->v + l + x * 4) & 0xffffff;
        }
    }
    /* the cursor: 64x64, ARGB, premultiplied or not is not looked at */
    uint32_t cc = c[0x480 / 4];
    uint64_t ca;
    if (cc & 0x80000000 && c[0x48c / 4] && object(s, 0, c[0x48c / 4], &ca)) {
        uint32_t pos = R(0x640000 + (13 + h) * 0x1000 + 0x84);
        int cx = (int16_t)pos, cy = (int16_t)(pos >> 16), k = (cc >> 26 & 3) == 1 ? 64 : 32;
        ca += (uint64_t)c[0x484 / 4] << 8;
        for (int y = 0; y < k; y++) for (int x = 0; x < k; x++) {
            uint32_t p = v32(s, ca + (y * k + x) * 4);
            if (p >> 24 > 127 && cx + x >= 0 && cx + x < w && cy + y >= 0 && cy + y < ht) ((uint32_t *)(surface_data(f) + (size_t)surface_stride(f) * (cy + y)))[cx + x] = p & 0xffffff;
        }
    }
    s->frames++;
    qemu_console_update_full(s->con);
    return true;
}
static void picture_new(void *op) { }
static const GraphicHwOps gops = { .invalidate = picture_new, .gfx_update = picture };

/* ---- registers ---- */
static uint64_t reg_read(void *op, hwaddr a, unsigned n)
{
    Nvt *s = op;
    uint32_t v = 0;
    uint64_t t;

    if (a >= 0x700000 && a < 0x800000) { t = ((uint64_t)(R(0x1700) & 0xffffff) << 16) + (a & 0xfffff); phys(s, t, 0, &v, n, false); return le32_to_cpu(v); }
    if (a >= 0x300000 && a < 0x400000) { a &= 0xfffff; for (int i = n - 1; i >= 0; i--) v = v << 8 | (a + i < sizeof(s->rom) && !(R(0x88050) & 1) ? s->rom[a + i] : 0xff); return v; }
    if ((a & ~0xfffull) == 0x88000) { v = pci_default_read_config(&s->pci, a & 0xfff, n); return v; }
    t = qemu_clock_get_ns(QEMU_CLOCK_VIRTUAL);
    switch (a & ~3) {
    case 0x100: v = pending(s); break;
    case 0x64d008: case 0x64e008: v = 0x10; break;     /* room in the cursors' queues */
    case 0x9400: v = t & 0xffffffe0; break;
    case 0x9410: v = t >> 32; break;
    case 0x100c80: v = 0x00ff8000; break;
    case 0xd014: v = (R(0xd014) & ~0x30u) | (R(0xd014) & 1 ? 0x10 : 0) | (bitbang_i2c_set(&s->i2c, BITBANG_I2C_SDA, R(0xd014) >> 1 & 1) ? 0x20 : 0); break;
    case 0x616340: case 0x616b40: v = t / 15000 % 1100; break;
    default: v = R(a);
    }
    return n == 4 ? v : v >> (a & 3) * 8 & (n == 1 ? 0xff : 0xffff);
}
static void reg_write(void *op, hwaddr a, uint64_t v64_, unsigned n)
{
    Nvt *s = op;
    uint32_t v = v64_;
    int ch;

    if (a >= 0x700000 && a < 0x800000) { uint64_t t = ((uint64_t)(R(0x1700) & 0xffffff) << 16) + (a & 0xfffff); v = cpu_to_le32(v); phys(s, t, 0, &v, n, true); return; }
    if ((a & ~0xfffull) == 0x88000) {
        if ((a & 0xfff) == 0x68) irq(s, true);          /* ready for the next message */
        else if ((a & 0xfff) == 0x50) R(0x88050) = v;
        else pci_default_write_config(&s->pci, a & 0xfff, v, n);
        return;
    }
    if (n != 4) { uint32_t o = R(a), sh = (a & 3) * 8, m = (n == 1 ? 0xff : 0xffff) << sh; v = (o & ~m) | (v << sh & m); a &= ~3; }
    switch (a) {
    case 0x0: case 0x100: return;
    case 0x2100: case 0x2a00: case 0x25a8: case 0x25a0: case 0x259c: case 0x9100: case 0x61008c: case 0x61009c: case 0x6100ac: case 0x6100bc: case 0x6108bc:
        R(a) &= ~v;
        if (a == 0x25a8 && !R(a)) R(0x25a4) = 0;
        irq(s, false); return;
    case 0x2274: R(a) = v; runlist(s, v); irq(s, false); return;
    case 0x204: R(a) = v & 7; return;           /* three units that read rings */
    case 0x2634: R(a) = v & 0xfff; return;
    case 0x70000: case 0x70004: case 0x70010: R(a) = 0; return;                    /* flushes are done at once */
    case 0xd014: VLOG("i2c %x", v); R(a) = v; bitbang_i2c_set(&s->i2c, BITBANG_I2C_SCL, v & 1); bitbang_i2c_set(&s->i2c, BITBANG_I2C_SDA, v >> 1 & 1); return;
    case 0x6101d0: if (v & 0x80000000 && s->super) super(s, s->super == 3 ? 0 : s->super + 1); irq(s, false); return;
    }
    if (a >= 0x800000 && a < 0x808000) {
        if ((a & 7) == 4) { uint32_t o = R(a) & 1; if (v & 0x400) o = 1; if (v & 0x800) o = 0; R(a) = (v & ~0xc01u) | o; if (v & 0x400) run(s, (a - 0x800000) / 8); return; }
    }
    if (a >= 0x610490 && a < 0x610490 + DCHANS * 16 && !(a & 0xc)) {
        ch = (a - 0x610490) / 16;
        R(a) = v & 0x7fe1ffff & ~0x00030000u;
        if (v & 1) R(a) |= ch >= 9 ? 0x10000 : 0;
        if (!(v & 1)) { memset(s->disp[ch], 0, sizeof(s->disp[ch])); if (!ch) s->super = 0; }
        else { VLOG("display channel %d on", ch); R(0x640004 + ch * 0x1000) = R(0x640000 + ch * 0x1000); }
        return;
    }
    if (a >= 0x61c004 && a < 0x61e004 && (a & 0x7ff) == 4) { R(a) = v & 0x7fffffff; return; }
    R(a) = v;
    if (a >= 0x640000 && a < 0x640000 + DCHANS * 0x1000 && !(a & 0xfff)) { drain(s, (a - 0x640000) >> 12); irq(s, false); return; }
    if (a == 0x140 || a == 0x640 || a == 0x644 || a == 0x2140 || a == 0x9140 || (a >= 0x610080 && a < 0x611000)) irq(s, false);
}
static const MemoryRegionOps reg_ops = { .read = reg_read, .write = reg_write, .endianness = DEVICE_LITTLE_ENDIAN, .valid = { 1, 4 }, .impl = { 1, 4 } };

static uint64_t win(Nvt *s, int bar, hwaddr a, uint64_t v, unsigned n, bool wr)
{
    uint32_t c = R(bar == 1 ? 0x1704 : 0x1714);
    uint64_t pa = a, x = cpu_to_le64(v);
    int t = 0;

    if (c & 0x80000000) {
        if (!walk(s, (uint64_t)(c & 0x3fffffff) << 12, a, &pa, &t)) { NERR("BAR%d: %s %llx: not mapped", bar, wr ? "write" : "read", (unsigned long long)a); return ~0ull; }
    }
    if (!wr) x = 0;
    if (!phys(s, pa, t, &x, n, wr)) NERR("BAR%d: %llx leads to %llx (%d)", bar, (unsigned long long)a, (unsigned long long)pa, t);
    /* the end of a channel's ring moved */
    if (wr && bar == 1 && (pa & 0x1ff) == 0x8c && t == 0)
        for (int i = 0; i < CHANS; i++) if (s->runs[i] && (v64(s, inst_of(s, i) + 8) & 0xfffffffe00ull) == (pa & ~0x1ffull)) run(s, i);
    return le64_to_cpu(x);
}
static uint64_t b1r(void *o, hwaddr a, unsigned n) { return win(o, 1, a, 0, n, false); }
static void b1w(void *o, hwaddr a, uint64_t v, unsigned n) { win(o, 1, a, v, n, true); }
static uint64_t b2r(void *o, hwaddr a, unsigned n) { return win(o, 2, a, 0, n, false); }
static void b2w(void *o, hwaddr a, uint64_t v, unsigned n) { win(o, 2, a, v, n, true); }
static const MemoryRegionOps b1_ops = { .read = b1r, .write = b1w, .endianness = DEVICE_LITTLE_ENDIAN, .valid = { 1, 8 }, .impl = { 1, 8 } };
static const MemoryRegionOps b2_ops = { .read = b2r, .write = b2w, .endianness = DEVICE_LITTLE_ENDIAN, .valid = { 1, 8 }, .impl = { 1, 8 } };
static uint64_t ior(void *o, hwaddr a, unsigned n) { return 0; }
static void iow(void *o, hwaddr a, uint64_t v, unsigned n) { }
static const MemoryRegionOps io_ops = { .read = ior, .write = iow, .endianness = DEVICE_LITTLE_ENDIAN };

static void nvt_reset(DeviceState *d)
{
    Nvt *s = NVT(d);
    if (!s->r) return;
    memset(s->r, 0, 16 * MiB);
    memset(s->runs, 0, sizeof(s->runs));
    memset(s->core, 0, sizeof(s->core)); memset(s->base, 0, sizeof(s->base)); memset(s->disp, 0, sizeof(s->disp));
    s->super = 0;
    R(0x0) = 0x0e7040a2;
    R(0x101000) = 0x40;                 /* crystal: 27 MHz */
    R(0x22438) = 1; R(0x11020c) = VRAM / MiB; R(0x2243c) = 1; R(0x120070) = 1;
    R(0x17e8dc) = 1 << 28;
    R(0x204) = 7; R(0x2390) = 1; R(0x2394) = 2; R(0x2398) = 4;
    for (int i = 0; i < 3; i++) {       /* copy engines 0 to 2, each on a run list of its own */
        R(0x22700 + i * 12) = 0x80000001 | 0x104000 | (i ? 0x1000 * i : 0) | 4 | (0x15 + i) << 3;
        R(0x22704 + i * 12) = 0x80000002 | 0x3c | i << 26 | i << 21 | (5 + i) << 15 | (6 + i) << 9;
        R(0x22708 + i * 12) = 0x00000003 | (1 + i) << 2;
    }
    /* the graphics engine: one GPC of two TPCs. Its two processors say that they are ready, whatever the driver gives them; it draws nothing */
    R(0x22724) = 0x80000001 | 0x400000 | 4; R(0x22728) = 0x80000002 | 0x3c | 3 << 26 | 3 << 21 | 12 << 15 | 12 << 9; R(0x2272c) = 0x00000003;
    R(0x2390 + 3 * 4) = 8; R(0x409604) = 0x00010001; R(0x409800) = 0x80000001; R(0x409804) = 0x10000; R(0x502608) = 2; R(0x500c30) = 3;
    R(0x10a4d0) = 0x00800100; R(0x10a4dc) = 0x00800180;     /* the power processor's program started and has its two rings */
    R(0x22448) = HEADS; R(0x612004) = 0x0f00 | ((1 << HEADS) - 1);
    timer_mod(s->vblank, qemu_clock_get_ns(QEMU_CLOCK_VIRTUAL) + 16666667);
}
static void nvt_realize(PCIDevice *d, Error **errp)
{
    Nvt *s = NVT(d);

    s->r = g_malloc0(16 * MiB + 4096);
    s->v = qemu_anon_ram_alloc(VRAM, NULL, false, false);
    bios(s);
    memory_region_init_io(&s->regs, OBJECT(s), &reg_ops, s, "nv-regs", 16 * MiB);
    memory_region_init_io(&s->bar1, OBJECT(s), &b1_ops, s, "nv-bar1", 256 * MiB);
    memory_region_init_io(&s->bar2, OBJECT(s), &b2_ops, s, "nv-bar2", 32 * MiB);
    memory_region_init_io(&s->io, OBJECT(s), &io_ops, s, "nv-io", 128);
    pci_register_bar(d, 0, PCI_BASE_ADDRESS_SPACE_MEMORY, &s->regs);
    pci_register_bar(d, 1, PCI_BASE_ADDRESS_SPACE_MEMORY | PCI_BASE_ADDRESS_MEM_TYPE_64 | PCI_BASE_ADDRESS_MEM_PREFETCH, &s->bar1);
    pci_register_bar(d, 3, PCI_BASE_ADDRESS_SPACE_MEMORY | PCI_BASE_ADDRESS_MEM_TYPE_64 | PCI_BASE_ADDRESS_MEM_PREFETCH, &s->bar2);
    pci_register_bar(d, 5, PCI_BASE_ADDRESS_SPACE_IO, &s->io);
    pci_config_set_interrupt_pin(d->config, 1);
    if (msi_init(d, 0x68, 1, true, false, errp) < 0) return;
    s->ddc = i2c_init_bus(DEVICE(d), "ddc");
    bitbang_i2c_init(&s->i2c, s->ddc);
    i2c_slave_create_simple(s->ddc, TYPE_I2CDDC, 0x50);
    s->vblank = timer_new_ns(QEMU_CLOCK_VIRTUAL, vblank, s);
    s->con = qemu_graphic_console_create(DEVICE(d), 0, &gops, s);
}
static void nvt_exit(PCIDevice *d)
{
    Nvt *s = NVT(d);
    NLOG("%u copies, %u fences, %u modes, %u flips, %u frames shown", s->copies, s->fences, s->modesets, s->flips, s->frames);
    timer_free(s->vblank); qemu_graphic_console_close(s->con);
    qemu_anon_ram_free(s->v, VRAM); g_free(s->r);
}
static const Property nvt_props[] = { DEFINE_PROP_BOOL("verbose", Nvt, verbose, false) };
static void nvt_class(ObjectClass *k, const void *data)
{
    PCIDeviceClass *p = PCI_DEVICE_CLASS(k);
    DeviceClass *c = DEVICE_CLASS(k);
    p->realize = nvt_realize; p->exit = nvt_exit;
    p->vendor_id = 0x10de; p->device_id = 0x0fc6; p->revision = 0xa2; p->class_id = PCI_CLASS_DISPLAY_VGA;
    p->subsystem_vendor_id = 0x10de; p->subsystem_id = 0x0fc6;
    device_class_set_legacy_reset(c, nvt_reset);
    device_class_set_props(c, nvt_props);
}
static const TypeInfo nvt_type = {
    .name = TYPE_NVT, .parent = TYPE_PCI_DEVICE, .instance_size = sizeof(Nvt), .class_init = nvt_class,
    .interfaces = (const InterfaceInfo[]) { { INTERFACE_CONVENTIONAL_PCI_DEVICE }, { } },
};
static void nvt_register(void) { type_register_static(&nvt_type); }
type_init(nvt_register)
