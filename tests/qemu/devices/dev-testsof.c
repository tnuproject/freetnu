/*
 * intel-hda-dsp: QEMU's HD Audio controller with a simulated audio DSP
 * (cAVS 2.5, as in Tiger Lake), for the tests of FreeTNU's microphone driver.
 *
 * Included at the end of hw/audio/intel-hda.c. It simulates what a host sees:
 * the extended capabilities, the core's power and reset bits, the ROM that
 * takes a firmware through an output stream, and the firmware's side of the
 * IPC (version 3) with the checks the real one makes. Two microphones: 440 Hz
 * on the left, 880 Hz on the right, quiet and with a DC offset.
 *
 * What the driver does wrong is reported on standard error as "sof: ERROR".
 * fail=N makes the first N boots fail, crash=N kills the firmware after N
 * messages (once).
 *
 * SPDX-License-Identifier: GPL-2.0-or-later
 */
#include "qemu/timer.h"
#include <math.h>

#define TYPE_HDA_DSP "intel-hda-dsp"
typedef struct { uint32_t id, type, source, sink; } DspComp;
typedef struct HdaDsp {
    IntelHDAState hda;
    MemoryRegion bar, llch, pp, spib, vs, dpib;
    uint32_t cs, tdr, tda, idr, ida, cctl, ppctl, spbctl, spb[8], em2, dpos[8];
    uint8_t ltrp, win[0x80000];
    QEMUTimer *rom, *tick;
    enum { OFF, ROM_WAIT, ROM_READY, RUNNING, DEAD } state;
    int tag, boots, msgs, fail, crash;
    DspComp comp[8]; int ncomp, links;
    bool complete, dai, params, active;
    int stream; double t; uint64_t next;
} HdaDsp;
DECLARE_INSTANCE_CHECKER(HdaDsp, HDADSP, TYPE_HDA_DSP)

#define DLOG(...) do { fprintf(stderr, "sof: " __VA_ARGS__); fputc('\n', stderr); } while (0)
#define DERR(...) DLOG("ERROR: " __VA_ARGS__)

static void dsp_off(HdaDsp *s) { s->state = OFF; s->ncomp = s->links = s->msgs = 0; s->complete = s->dai = s->params = s->active = false; timer_del(s->rom); timer_del(s->tick); }

/* The image that the stream with the ROM's tag gives; NULL while there is none */
static GByteArray *dsp_take(HdaDsp *s)
{
    IntelHDAState *d = &s->hda; int n; IntelHDAStream *st = NULL;
    for (n = 4; n < 8; n++) if ((d->st[n].ctl & 2) && ((d->st[n].ctl >> 20) & 15) == s->tag) { st = &d->st[n]; break; }
    if (!st) return NULL;
    if (n - 4 != s->tag - 1) DERR("the ROM's stream has tag %d but is output %d", s->tag, n - 4);
    if (!(s->ppctl & (1u << 30))) DERR("GPROCEN is off");
    if (!(s->ppctl & (1u << n))) DERR("the firmware stream is not decoupled");
    if (!(s->spbctl & (1u << n)) || s->spb[n] != st->cbl) DERR("SPIB %x for %x bytes", s->spb[n], st->cbl);
    if (s->em2 & (1u << 13)) DERR("L1 is allowed while the firmware loads");
    if (st->bentries > 256) DERR("%u pieces", st->bentries);
    GByteArray *image = g_byte_array_new();
    for (int i = 0; i < st->bentries; i++) {
        g_autofree uint8_t *b = g_malloc(st->bpl[i].len);
        pci_dma_read(&d->pci, st->bpl[i].addr, b, st->bpl[i].len);
        g_byte_array_append(image, b, st->bpl[i].len);
    }
    g_autofree char *sum = g_compute_checksum_for_data(G_CHECKSUM_SHA256, image->data, image->len);
    DLOG("firmware: %u bytes in %u parts, sha256 %s", image->len, st->bentries, sum);
    if (image->len != st->cbl) DERR("the descriptors give %u bytes, the stream says %u", image->len, st->cbl);
    return image;
}

/* the ROM: first ready, then (when the stream runs) the firmware */
static void dsp_rom(void *op)
{
    HdaDsp *s = op;
    if (s->state == ROM_WAIT) {
        s->state = ROM_READY; stl_le_p(s->win, 1);
        timer_mod(s->rom, qemu_clock_get_ms(QEMU_CLOCK_VIRTUAL) + 2); return;
    }
    if (s->state != ROM_READY) return;
    GByteArray *image = dsp_take(s);
    if (!image) { timer_mod(s->rom, qemu_clock_get_ms(QEMU_CLOCK_VIRTUAL) + 2); return; }
    uint32_t first = ldl_be_p(image->data); g_byte_array_free(image, true);
    if (first != 0x24453404 && (first >> 16) != 0x2443 && (first >> 24) != 0x24) { DERR("not a firmware image (%08x)", first); stl_le_p(s->win, 0x8000002b); stl_le_p(s->win + 4, 43); return; }
    if (s->boots++ < s->fail) { DLOG("boot %d fails on purpose", s->boots); stl_le_p(s->win + 4, 44); return; }
    stl_le_p(s->win, 5);
    uint8_t *m = s->win + 0x1000; memset(m, 0, 0x100); stl_le_p(m, 108); stl_le_p(m + 4, 0x70000000);
    s->tdr = 0x80000000u; s->state = RUNNING; DLOG("firmware running");
}

static void dsp_tick(void *op)
{
    HdaDsp *s = op; IntelHDAState *d = &s->hda;
    if (!s->active) return;
    IntelHDAStream *st = &d->st[s->stream];
    if (!(st->ctl & 2) || !st->bpl) { DERR("the stream stopped before the DSP was told"); s->active = false; return; }
    for (int f = 0; f < 48; f++) {
        int32_t v[2];
        v[0] = cpu_to_le32((int32_t)((0.02 * sin(2 * M_PI * 440 * s->t) + 0.05) * 2147483647.0) & ~0xff);
        v[1] = cpu_to_le32((int32_t)((0.01 * sin(2 * M_PI * 880 * s->t) - 0.03) * 2147483647.0) & ~0xff);
        s->t += 1.0 / 48000;
        pci_dma_write(&d->pci, st->bpl[st->be].addr + st->bp, v, 8);
        st->bp += 8; st->lpib += 8;
        if (st->bp >= st->bpl[st->be].len) { st->bp = 0; if (++st->be >= st->bentries) { st->be = 0; st->lpib = 0; } }
    }
    s->dpos[s->stream] = st->lpib;
    s->next += 1000000; timer_mod_ns(s->tick, s->next);
}

static DspComp *dsp_find(HdaDsp *s, uint32_t id) { for (int i = 0; i < s->ncomp; i++) if (s->comp[i].id == id) return &s->comp[i]; return NULL; }
#define W(o) ldl_le_p(m + (o))
#define H(o) lduw_le_p(m + (o))
#define BAD(...) do { DERR(__VA_ARGS__); return -22; } while (0)
#define SIZE(n) do { if (size != (n)) BAD("message %08x has %u bytes, not %u", cmd, size, (unsigned)(n)); } while (0)

static int dsp_message(HdaDsp *s, const uint8_t *m)
{
    uint32_t size = W(0), cmd = W(4);
    if (size < 8 || size > 384) BAD("message size %u", size);
    switch (cmd) {
    case 0x30100000: SIZE(48);
        if (dsp_find(s, W(8))) BAD("pipeline %u exists", W(8));
        if (W(24) != 1000 || W(44) != 1) BAD("pipeline period %u, time domain %u", W(24), W(44));
        s->comp[s->ncomp++] = (DspComp){ W(8), 100 }; return 0;
    case 0x30010000: case 0x30200000: {
        uint32_t id = W(8), type = W(12);
        if (dsp_find(s, id)) BAD("component %u exists", id);
        if (s->ncomp == 8) BAD("too many components");
        if (W(20) || W(24)) BAD("core %u, extra data %u", W(20), W(24));
        if (cmd == 0x30200000) { SIZE(44); if (type != 12 || W(28) < 384 || !(W(32) & 0x20)) BAD("buffer type %u size %u caps %x", type, W(28), W(32)); }
        else {
            if (W(28) != 36) BAD("component configuration of %u bytes", W(28));
            if (W(48) != 2) BAD("frame format %u", W(48));
            if (type == 1) { SIZE(76); if (W(64) != 1) BAD("host direction %u", W(64)); if (!W(40)) BAD("host without source periods"); }
            else if (type == 2) { SIZE(80); if (W(64) != 1 || W(68) || W(72) != 2) BAD("DAI direction %u index %u type %u", W(64), W(68), W(72)); if (!W(36)) BAD("DAI without sink periods"); }
            else BAD("component type %u", type);
        }
        s->comp[s->ncomp++] = (DspComp){ id, type }; return 0; }
    case 0x80010000: SIZE(216);
        if (W(8) != 2 || W(12)) BAD("DAI type %u index %u", W(8), W(12));
        { const uint8_t *q = m; m += 52;
          if (W(4) != 1) BAD("DMIC IPC version %u", W(4));
          if (W(8) < 100000 || W(12) > 19200000 || W(8) > W(12)) BAD("PDM clock %u-%u", W(8), W(12));
          if (W(16) != 48000 || (H(24) != 16 && H(24) != 32) || H(28) < 20 || H(30) > 80) BAD("rate %u bits %u duty %u-%u", W(16), H(24), H(28), H(30));
          if (W(32) < 1 || W(32) > 2) BAD("%u PDM controllers", W(32));
          if (W(44) < 10 || W(44) > 1000) BAD("ramp %u ms", W(44));
          m += 68; if (H(4) != 0 || H(6) != 1 || H(8) != 1) BAD("PDM 0: id %u microphones %u %u", H(4), H(6), H(8));
          m = q; }
        s->dai = true; return 0;
    case 0x30030000: { SIZE(16); DspComp *a = dsp_find(s, W(8)), *b = dsp_find(s, W(12));
        if (!a || !b || (a->type != 12 && b->type != 12)) BAD("connection %u -> %u", W(8), W(12));
        a->sink = b->id; b->source = a->id; s->links++; return 0; }
    case 0x30130000: { SIZE(12); DspComp *p = dsp_find(s, W(8)); if (!p || p->type != 100) BAD("no pipeline %u", W(8));
        if (s->links != 2 || !s->dai) BAD("pipeline completed with %d connections, microphones %d", s->links, s->dai); s->complete = true; return 0; }
    case 0x60010000: { SIZE(108); DspComp *p = dsp_find(s, W(8)); if (!p || p->type != 1) BAD("parameters for %u", W(8));
        if (!s->complete) BAD("parameters before the pipeline is complete"); if (s->active) BAD("parameters while running"); if (s->params) BAD("parameters twice");
        m += 24; if (W(0) != 84 || W(4) != 28) BAD("parameter sizes %u %u", W(0), W(4));
        uint32_t bytes = W(16); if (W(32) != 1 || W(36) != 2 || W(44) != 48000) BAD("direction %u format %u rate %u", W(32), W(36), W(44));
        int tag = H(48); if (H(50) != 2 || H(52) != 4 || H(54) != 4) BAD("channels %u bytes %u %u", H(50), H(52), H(54));
        if (H(64)) BAD("extra data %u", H(64));
        if (tag < 1 || tag > 4) BAD("stream tag %d", tag); s->stream = tag - 1;
        IntelHDAStream *st = &s->hda.st[s->stream];
        if (((st->ctl >> 20) & 15) != tag) BAD("input %d has tag %u, not %d", s->stream, (st->ctl >> 20) & 15, tag);
        if (!(s->ppctl & (1u << s->stream))) BAD("input %d is not decoupled", s->stream);
        if (st->cbl != bytes || st->fmt != 0x41) BAD("input of %u bytes (told %u), format %x", st->cbl, bytes, st->fmt);
        s->params = true; s->dpos[s->stream] = 0; return 0; }
    case 0x60040000: SIZE(12); if (!s->params || s->active) BAD("start: parameters %d, running %d", s->params, s->active);
        if (!(s->hda.st[s->stream].ctl & 2)) BAD("start before the DMA runs");
        s->active = true; s->next = qemu_clock_get_ns(QEMU_CLOCK_VIRTUAL) + 1000000; timer_mod_ns(s->tick, s->next); DLOG("microphones on"); return 0;
    case 0x60050000: SIZE(12); if (!s->active) BAD("stop: not running"); s->active = false; timer_del(s->tick); DLOG("microphones off"); return 0;
    case 0x60030000: SIZE(12); if (!s->params) BAD("free: no parameters"); if (s->active) BAD("free while running"); s->params = false; return 0;
    }
    BAD("unknown message %08x", cmd);
}

static uint64_t dsp_read(void *op, hwaddr a, unsigned size)
{
    HdaDsp *s = op; uint32_t v = 0;
    if (a >= 0x80000) { memcpy(&v, s->win + a - 0x80000, size); return v; }
    switch (a & ~3) { case 4: v = s->cs; break; case 0xc0: v = s->tdr; break; case 0xc4: v = s->tda; break; case 0xd0: v = s->idr; break; case 0xd4: v = s->ida; break; case 0xe8: v = s->cctl; break; }
    return v >> (8 * (a & 3));
}
static void dsp_write(void *op, hwaddr a, uint64_t val, unsigned size)
{
    HdaDsp *s = op; uint32_t v = val;
    if (a >= 0x80000) { if (a < 0xa0000 || a >= 0xa2000) { DERR("write to %x", (unsigned)a); return; } memcpy(s->win + a - 0x80000, &v, size); return; }
    if (size != 4) { DERR("%u byte write to %x", size, (unsigned)a); return; }
    switch (a) {
    case 4: {
        uint32_t old = s->cs, on = (v >> 16) & 15, stall = (v >> 8) & 15, rst = v & 15;
        if (~on & (old >> 24) & ~rst & 15) DERR("core powered down without a reset");
        s->cs = rst | stall << 8 | on << 16 | on << 24;
        bool was = (old >> 24 & 1) && !(old & 0x101), now = (on & 1) && !(s->cs & 0x101);
        if (was && !now) dsp_off(s);
        if (!was && now) {
            if (!(s->idr & 0x80000000u) || !(s->idr & 0x01004000)) { DERR("the core starts without a ROM command (%08x)", s->idr); return; }
            s->tag = ((s->idr >> 9) & 31) + 1; s->idr &= 0x7fffffff; s->ida |= 0x80000000u; s->state = ROM_WAIT; stl_le_p(s->win, 0);
            timer_mod(s->rom, qemu_clock_get_ms(QEMU_CLOCK_VIRTUAL) + 3);
        }
        break; }
    case 0xc0: if (v & 0x80000000u) s->tdr = 0; break;
    case 0xc4: break;
    case 0xd0:
        s->idr = v; if (s->state != RUNNING || !(v & 0x80000000u)) break;
        if (s->ida & 0x80000000u) DERR("a message before the last answer was taken");
        if (s->tdr) DERR("a message of the DSP was never taken");
        s->msgs++;
        if (s->crash && s->msgs == s->crash) { s->crash = 0; DLOG("firmware crashes on purpose"); s->state = DEAD; s->active = false; s->tdr = 0x8dead006; break; }
        int r = dsp_message(s, s->win + 0x20000);
        memset(s->win + 0x20000, 0, 12); stl_le_p(s->win + 0x20000, 12); stl_le_p(s->win + 0x20004, 0x10000000); stl_le_p(s->win + 0x20008, r);
        s->idr &= 0x7fffffff; s->ida |= 0x80000000u; break;
    case 0xd4: if (v & 0x80000000u) s->ida &= 0x7fffffff; break;
    case 0xe8: s->cctl = v; break;
    default: DERR("write %08x to register %x", v, (unsigned)a);
    }
}
static const MemoryRegionOps dsp_ops = { .read = dsp_read, .write = dsp_write, .endianness = DEVICE_LITTLE_ENDIAN, .impl = { .min_access_size = 1, .max_access_size = 4 } };

/* small register blocks inside the controller's BAR */
static uint64_t llch_read(void *op, hwaddr a, unsigned size) { return a == 0 ? 0x700 : 0; }
static uint64_t pp_read(void *op, hwaddr a, unsigned size) { HdaDsp *s = op; return a == 0 ? 3u << 16 : a == 4 ? s->ppctl : 0; }
static uint64_t spib_read(void *op, hwaddr a, unsigned size) { HdaDsp *s = op; return a == 0 ? (4u << 16 | 0x800) : a == 4 ? s->spbctl : a >= 8 && a < 72 && !(a & 7) ? s->spb[(a - 8) / 8] : 0; }
static uint64_t vs_read(void *op, hwaddr a, unsigned size) { HdaDsp *s = op; return a == 0 ? s->em2 : a == 0x18 ? s->ltrp : 0; }
static uint64_t dpib_read(void *op, hwaddr a, unsigned size) { HdaDsp *s = op; return (a & 31) == 4 ? s->dpos[a / 32] : 0; }
static void none_write(void *op, hwaddr a, uint64_t v, unsigned size) { }
static void pp_write(void *op, hwaddr a, uint64_t v, unsigned size) { HdaDsp *s = op; if (a == 4) s->ppctl = v; }
static void spib_write(void *op, hwaddr a, uint64_t v, unsigned size) { HdaDsp *s = op; if (a == 4) s->spbctl = v; else if (a >= 8 && a < 72 && !(a & 7)) s->spb[(a - 8) / 8] = v; }
static void vs_write(void *op, hwaddr a, uint64_t v, unsigned size) { HdaDsp *s = op; if (a == 0) s->em2 = v; else if (a == 0x18) s->ltrp = v; }
#define OPS(n, w) static const MemoryRegionOps n##_ops = { .read = n##_read, .write = w, .endianness = DEVICE_LITTLE_ENDIAN }
OPS(llch, none_write); OPS(pp, pp_write); OPS(spib, spib_write); OPS(vs, vs_write); OPS(dpib, none_write);

static void dsp_realize_as(PCIDevice *pci, Error **errp, const MemoryRegionOps *ops, uint32_t size, QEMUTimerCB *rom, QEMUTimerCB *tick)
{
    HdaDsp *s = HDADSP(pci); IntelHDAState *d = &s->hda; Object *o = OBJECT(s);
    intel_hda_realize(pci, errp); if (*errp) return;
    memory_region_init_io(&s->llch, o, &llch_ops, s, "sof-llch", 4); memory_region_add_subregion_overlap(&d->container, 0x14, &s->llch, 1);
    memory_region_init_io(&s->spib, o, &spib_ops, s, "sof-spib", 0x100); memory_region_add_subregion_overlap(&d->container, 0x700, &s->spib, 1);
    memory_region_init_io(&s->pp, o, &pp_ops, s, "sof-pp", 0x100); memory_region_add_subregion_overlap(&d->container, 0x800, &s->pp, 1);
    memory_region_init_io(&s->vs, o, &vs_ops, s, "sof-vs", 0x20); memory_region_add_subregion_overlap(&d->container, 0x1030, &s->vs, 1);
    memory_region_init_io(&s->dpib, o, &dpib_ops, s, "sof-dpib", 0x100); memory_region_add_subregion_overlap(&d->container, 0x1080, &s->dpib, 1);
    memory_region_init_io(&s->bar, o, ops, s, "sof-dsp", size);
    pci_register_bar(pci, 4, PCI_BASE_ADDRESS_MEM_TYPE_64, &s->bar);
    pci_set_long(pci->wmask + 0x44, 0xff); pci_set_long(pci->wmask + 0x48, 0xffff); pci_set_long(pci->config + 0x48, 0x42);
    s->rom = timer_new_ms(QEMU_CLOCK_VIRTUAL, rom, s); s->tick = timer_new_ns(QEMU_CLOCK_VIRTUAL, tick, s);
    s->cs = 0x0f0f; s->em2 = 1u << 13;
}
static void dsp_realize(PCIDevice *pci, Error **errp) { dsp_realize_as(pci, errp, &dsp_ops, 0x100000, dsp_rom, dsp_tick); }
static const Property dsp_props[] = { DEFINE_PROP_INT32("fail", HdaDsp, fail, 0), DEFINE_PROP_INT32("crash", HdaDsp, crash, 0) };
static void dsp_class_init(ObjectClass *klass, const void *data)
{
    DeviceClass *dc = DEVICE_CLASS(klass); PCIDeviceClass *k = PCI_DEVICE_CLASS(klass);
    k->realize = dsp_realize; k->device_id = 0xa0c8; k->revision = 0x20; k->class_id = PCI_CLASS_MULTIMEDIA_AUDIO;
    dc->desc = "HD Audio with a simulated DSP and digital microphones"; dc->vmsd = NULL; device_class_set_props(dc, dsp_props);
}
static const TypeInfo dsp_info = { .name = TYPE_HDA_DSP, .parent = TYPE_INTEL_HDA_GENERIC, .instance_size = sizeof(HdaDsp), .class_init = dsp_class_init };
static void dsp_register(void) { type_register_static(&dsp_info); }
type_init(dsp_register)
