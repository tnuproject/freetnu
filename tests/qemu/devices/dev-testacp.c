/*
 * testacp: AMD's audio coprocessor with two digital microphones, for the tests of
 * FreeTNU's driver for it (kernel/src/drivers/acp.rs).
 *
 * Not part of QEMU. To build one with it (docs/testing.md): copy the file to
 * hw/audio/ and add it to hw/audio/meson.build beside hda-codec.c.
 *
 *   rev=N    0x01, 0x60, 0x63 or 0x70: which generation it is
 *   mics=N   0: open lines; 1: one microphone, on the left; 2: two of them
 *   dead=on  the samples never come
 *   pins=N   what its pins are used for (4: microphones)
 *
 * 440 Hz on the left and 880 Hz on the right, quiet and with a DC offset. What the
 * driver does wrong is reported on standard error as "acp: ERROR".
 *
 * SPDX-License-Identifier: GPL-2.0-or-later
 */
#include "qemu/osdep.h"
#include "qemu/module.h"
#include "qemu/timer.h"
#include "hw/core/qdev-properties.h"
#include "hw/pci/pci.h"
#include "hw/pci/pci_device.h"
#include "qom/object.h"
#include <math.h>

#define TYPE_TESTACP "testacp"
OBJECT_DECLARE_SIMPLE_TYPE(TestAcp, TESTACP)

struct TestAcp {
    PCIDevice pci;
    MemoryRegion bar;
    uint8_t rev; uint32_t mics, pins; bool dead;
    bool power, reset, run;
    uint32_t control, mux, doze, irq[3], page, table, paging;
    uint32_t enable, dma, ring, size, mark, channels, decimate, misc, clock;
    uint32_t sram[256];
    uint64_t count, high, t;
    uint32_t pos, errors;
    QEMUTimer *timer;
};

#define SAY(...) do { fprintf(stderr, "acp: " __VA_ARGS__); fputc('\n', stderr); } while (0)
#define ERR(...) do { if (s->errors++ < 50) { SAY("ERROR: " __VA_ARGS__); } } while (0)

static bool old(TestAcp *s) { return s->rev == 1; }
static uint32_t parts(TestAcp *s) { return s->rev >= 0x70 ? 0x1f : 1; }

static void forget(TestAcp *s)
{
    s->run = false;
    s->mux = s->page = s->table = s->paging = s->enable = s->dma = s->ring = s->size = s->mark = s->channels = s->decimate = s->misc = s->clock = 0;
    s->pos = 0;
}

static void start(TestAcp *s)
{
    if (!s->enable) { ERR("the DMA starts before the microphones"); }
    if (s->clock != 7) { ERR("clock %u", s->clock); }
    if (s->decimate != 2 || s->channels) { ERR("decimation %u, channels %u", s->decimate, s->channels); }
    if ((s->misc >> 3 & 3) != 3) { ERR("the gain is %u", s->misc >> 3 & 3); }
    if (s->rev < 0x63 && s->mux != 3) { ERR("no clock is chosen"); }
    if (s->rev >= 0x63 && s->doze) { ERR("it dozes"); }
    if (s->page != 2 || s->table != ((old(s) ? 0x02050000u : 0x03800000u) | 1u << 31) || !(s->paging & 1)) { ERR("page table %x, size %u, %s", s->table, s->page, s->paging & 1 ? "on" : "off"); }
    if (s->ring != 0x4000000 || s->size < 16384 || s->size > 32768 || s->size % 4096) { ERR("ring at %x, %u bytes", s->ring, s->size); }
    if (s->irq[0] && s->irq[1]) { SAY("interrupts are on"); }
    if (!(pci_get_word(s->pci.config + PCI_COMMAND) & PCI_COMMAND_MASTER)) { ERR("it may not write to memory"); }
    SAY("starts");
    s->run = true; s->pos = 0;
}

/* 10 ms */
static void tick(void *op)
{
    TestAcp *s = op;
    timer_mod(s->timer, qemu_clock_get_ms(QEMU_CLOCK_VIRTUAL) + 10);
    if (!s->run || s->dead || !s->size) { return; }
    for (int i = 0; i < 480; i++, s->t++) {
        int32_t v[2];
        for (int c = 0; c < 2; c++) {
            v[c] = c < s->mics ? (int32_t)((0.05 + 0.02 * sin(2 * M_PI * (c ? 880 : 440) * s->t / 48000.0)) * 2147483647.0) + (int32_t)(g_random_int() & 0xffff) : -0x40000000;
        }
        uint32_t lo = s->sram[s->pos / 4096 * 2], hi = s->sram[s->pos / 4096 * 2 + 1];
        if (!(hi >> 31)) { ERR("page %u is not there", s->pos / 4096); s->run = false; return; }
        pci_dma_write(&s->pci, ((uint64_t)(hi & 0x7fffffff) << 32 | lo) + s->pos % 4096, v, 8);
        s->pos = (s->pos + 8) % s->size; s->count += 8;
    }
}

static uint64_t rd(void *op, hwaddr a, unsigned n)
{
    TestAcp *s = op;
    hwaddr ps = old(s) ? 0x1420 : 0x1028;
    if (a == ps) { return s->power ? 0 : 2; }
    if (!s->power) { ERR("%x is read without power", (unsigned)a); return ~0u; }
    if (a >= 0x10000 && a < 0x10400) { return s->sram[(a - 0x10000) / 4]; }
    switch (a) {
    case 0x1000: return s->reset ? 0x10001 : 0;
    case 0x1004: return s->control;
    case 0x1440: if (!old(s)) { return s->pins; } break;
    case 0x2c04: return s->enable;
    case 0x2c08: return s->dma;
    case 0x2c18: return s->count >> 32;
    case 0x2c1c: return (uint32_t)s->count;
    case 0x2c5c: return s->misc;
    }
    ERR("%x is read", (unsigned)a);
    return 0;
}

static void wr(void *op, hwaddr a, uint64_t v, unsigned n)
{
    TestAcp *s = op;
    hwaddr irq = old(s) ? 0x1800 : 0x1a00;
    if (a == (old(s) ? 0x141c : 0x1024)) { s->power = (v & parts(s)) == parts(s); return; }
    if (!s->power) { ERR("%x is written without power", (unsigned)a); return; }
    if (a >= 0x10000 && a < 0x10400) { s->sram[(a - 0x10000) / 4] = v; return; }
    if (a == irq) { s->irq[0] = v; return; }
    if (a == irq + 4) { s->irq[1] = v; return; }
    if (a == irq + (old(s) ? 8 : 12)) { return; }
    if (a == (old(s) ? 0x1424 : 0x102c) && s->rev < 0x63) { s->mux = v; return; }
    if (a == 0x1014 && s->rev >= 0x63) { s->doze = v; return; }
    switch (a) {
    case 0x1000:
        if (v) { if (s->run) { ERR("reset while it runs"); } forget(s); }
        s->reset = v;
        break;
    case 0x1004: s->control = v; break;
    case 0x0c00: s->page = v; break;
    case 0x0c04: s->table = v; break;
    case 0x0c40: s->paging = v; break;
    case 0x2c04: if (!v && s->run) { ERR("the microphones go off before the DMA"); } s->enable = v; break;
    case 0x2c08:
        if (v & 1) { if (!s->run) { start(s); } s->dma = 3; } else { if (s->run) { SAY("stops"); } s->run = false; s->dma = 0; }
        break;
    case 0x2c0c: s->ring = v; break;
    case 0x2c10: s->size = v; break;
    case 0x2c20: s->mark = v; break;
    case 0x2c24: break;
    case 0x2c28: s->channels = v; break;
    case 0x2c2c: s->decimate = v; break;
    case 0x2c5c: s->misc = v; break;
    case 0x2c60: s->clock = v; break;
    default: ERR("%x is written (%x)", (unsigned)a, (unsigned)v);
    }
}
static const MemoryRegionOps ops = { .read = rd, .write = wr, .valid = { .min_access_size = 4, .max_access_size = 4 }, .endianness = DEVICE_LITTLE_ENDIAN };

static void realize(PCIDevice *d, Error **errp)
{
    TestAcp *s = TESTACP(d);
    pci_config_set_revision(d->config, s->rev);
    memory_region_init_io(&s->bar, OBJECT(s), &ops, s, "testacp", 0x80000);
    pci_register_bar(d, 0, PCI_BASE_ADDRESS_SPACE_MEMORY, &s->bar);
    /* (it does not begin at zero: the driver has to look) */
    s->count = 0xfffff000;
    s->timer = timer_new_ms(QEMU_CLOCK_VIRTUAL, tick, s);
    timer_mod(s->timer, qemu_clock_get_ms(QEMU_CLOCK_VIRTUAL) + 10);
}
static void gone(PCIDevice *d) { timer_free(TESTACP(d)->timer); }
static void reset(DeviceState *dev) { TestAcp *s = TESTACP(dev); forget(s); s->power = false; }

static const Property props[] = {
    DEFINE_PROP_UINT8("rev", TestAcp, rev, 0x60),
    DEFINE_PROP_UINT32("mics", TestAcp, mics, 2),
    DEFINE_PROP_UINT32("pins", TestAcp, pins, 4),
    DEFINE_PROP_BOOL("dead", TestAcp, dead, false),
};
static void class_init(ObjectClass *klass, const void *data)
{
    DeviceClass *dc = DEVICE_CLASS(klass);
    PCIDeviceClass *k = PCI_DEVICE_CLASS(klass);
    k->realize = realize; k->exit = gone;
    k->vendor_id = 0x1022; k->device_id = 0x15e2; k->class_id = 0x0480;
    dc->desc = "AMD audio coprocessor for tests";
    device_class_set_legacy_reset(dc, reset);
    device_class_set_props(dc, props);
}
static const TypeInfo info = {
    .name = TYPE_TESTACP, .parent = TYPE_PCI_DEVICE, .instance_size = sizeof(TestAcp), .class_init = class_init,
    .interfaces = (const InterfaceInfo[]) { { INTERFACE_CONVENTIONAL_PCI_DEVICE }, { } },
};
static void register_types(void) { type_register_static(&info); }
type_init(register_types)
