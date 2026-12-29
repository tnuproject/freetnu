/*
 * hda-testhdmi: the audio codec of a graphics card, for the tests of FreeTNU's
 * sound for displays (kernel/src/drivers/hdmi.rs).
 *
 * Not part of QEMU. To build one with it (docs/testing.md): copy the file to
 * hw/audio/ and add it to hw/audio/meson.build beside hda-codec.c.
 *
 * Two converters (3, 4), three sockets (5, 6, 7), and the vendor's widget (2).
 * vid= says whose it is: Intel's newer ones hide two of the sockets until they
 * are told not to, NVIDIA's and Intel's older ones pass on what the display says
 * of itself (ELD). What can be changed while it runs (qom-set):
 *
 *   there   sockets with a display, one bit each (1: 5, 2: 6, 4: 7)
 *   power   off: nobody answers; with power again everything is forgotten
 *
 * Sound that reaches a display as it should is written to out=FILE, followed by
 * the number of the socket. What the driver does wrong is reported on standard
 * error as "hdmi: ERROR".
 *
 * SPDX-License-Identifier: GPL-2.0-or-later
 */
#include "qemu/osdep.h"
#include "qapi/error.h"
#include "qapi/visitor.h"
#include "qemu/module.h"
#include "qemu/timer.h"
#include "hw/core/qdev-properties.h"
#include "hw/pci/pci.h"
#include "intel-hda.h"
#include "qom/object.h"

#define TYPE_TESTHDMI "hda-testhdmi"
OBJECT_DECLARE_SIMPLE_TYPE(TestHdmi, TESTHDMI)

typedef struct { uint8_t ps, stream, digi, count; uint16_t fmt; uint32_t said; } Cvt;
typedef struct { uint8_t ps, sel, ctl, at, xmit, dip[32], slot[8]; bool amp; FILE *f; uint64_t bytes; } Pin;
struct TestHdmi {
    HDACodecDevice hda;
    char *out;
    uint32_t vid, there;
    bool power, dp, open;
    uint8_t ps;
    Cvt cvt[2];
    Pin pin[3];
    bool running[16];
    /* streams that were for us: they go on when nobody listens, as real ones do */
    uint16_t ours;
    QEMUTimer *timer;
    uint32_t errors;
};

#define SAY(...) do { fprintf(stderr, "hdmi: " __VA_ARGS__); fputc('\n', stderr); } while (0)
#define ERR(...) do { if (s->errors++ < 50) { SAY("ERROR: " __VA_ARGS__); } } while (0)

static bool intel(TestHdmi *s) { return s->vid >> 16 == 0x8086; }
static bool newer(TestHdmi *s) { return intel(s) && (s->vid & 0xffff) >= 0x2807; }
static bool amd(TestHdmi *s) { return s->vid >> 16 == 0x1002; }

static void forget(TestHdmi *s)
{
    s->open = false;
    s->ps = 3;
    memset(s->cvt, 0, sizeof(s->cvt));
    for (int i = 0; i < 2; i++) { s->cvt[i].ps = 3; }
    for (int i = 0; i < 3; i++) {
        Pin *p = &s->pin[i];
        FILE *f = p->f; uint64_t n = p->bytes;
        memset(p, 0, sizeof(*p));
        p->f = f; p->bytes = n; p->ps = 3;
    }
}

/* CEA-861 ELD: version 2, the name, one format */
static int eld(TestHdmi *s, uint8_t *b)
{
    const char *name = "Test Television";
    int n = strlen(name);
    memset(b, 0, 64);
    b[0] = 2 << 3; b[2] = (16 + n + 3 + 3) / 4;
    b[4] = 3 << 5 | n; b[5] = 1 << 4 | (s->dp ? 1 << 2 : 0); b[7] = 1;
    memcpy(b + 20, name, n);
    b[20 + n] = 0x09; b[21 + n] = 0x07; b[22 + n] = 0x07;
    return 64;
}

static void command(HDACodecDevice *hda, uint32_t nid, uint32_t data)
{
    TestHdmi *s = TESTHDMI(hda);
    uint32_t verb, x, r = 0;
    Cvt *c = nid == 3 || nid == 4 ? &s->cvt[nid - 3] : NULL;
    Pin *p = nid >= 5 && nid <= 7 ? &s->pin[nid - 5] : NULL;
    bool hidden = p && nid > 5 && newer(s) && !s->open;
    uint8_t *ps = nid == 1 ? &s->ps : c ? &c->ps : p ? &p->ps : NULL;

    if (!s->power) { return; }
    if ((data & 0x70000) == 0x70000) { verb = data >> 8 & 0xfff; x = data & 0xff; } else { verb = data >> 16 & 0xf; x = data & 0xffff; }

    switch (verb) {
    case 0xf00:
        if (nid == 0) { r = x == 0 ? s->vid : x == 2 ? 0x100000 : x == 4 ? 1 << 16 | 1 : 0; }
        else if (nid == 1) { r = x == 4 ? 2 << 16 | 6 : x == 5 ? 1 : 0; }
        else if (nid == 2) { r = x == 9 ? 0xf << 20 : 0; }
        else if (c) { r = x == 9 ? 0x0611 : x == 0xa ? 0x1e07f0 : x == 0xb ? 1 : 0; }
        else if (p) { r = x == 9 ? (4 << 20 | 0x0781 | 4 | 1 << 8) : x == 0xc ? (hidden ? 0 : 1 << 24 | 0x94) : x == 0xe ? (newer(s) ? 0 : 2) : 0; }
        break;
    case 0xf02: if (p && !newer(s) && x == 0) { r = 4 << 8 | 3; } break;
    case 0xf1c: if (p) { r = 0x185600f0 | (nid - 5) << 4; } break;
    case 0xf05: if (ps) { r = *ps | *ps << 4; } break;
    case 0x705: if (ps) { *ps = x & 3; } break;
    case 0xf81: if (nid == 2 && newer(s)) { r = s->open; } break;
    case 0x781: if (nid == 2 && newer(s)) { s->open = x & 1; } break;
    case 0xf09: if (p && !hidden && s->there >> (nid - 5) & 1) { r = 1u << 31 | (newer(s) || amd(s) ? 0 : 1 << 30); } break;
    case 0xf2e: if (p && x == 8 && !newer(s) && !amd(s)) { r = 64; } break;
    case 0xf2f:
        if (p && x < 64 && !newer(s) && !amd(s) && s->there >> (nid - 5) & 1) { uint8_t b[64]; eld(s, b); r = 1u << 31 | b[x]; }
        break;
    case 0xf01: if (p) { r = p->sel; } break;
    case 0x701:
        if (p) { if (x > 1) { ERR("socket %u: connection %u does not exist", nid, x); } else { p->sel = x; } }
        break;
    case 0xf07: if (p) { r = p->ctl; } break;
    case 0x707: if (p) { p->ctl = x; } break;
    case 0x3: if (p) { p->amp = !(x & 0x80); if (!(x & 0x8000)) { ERR("socket %u: amplifier of an input (%x)", nid, x); } } break;
    case 0xf06: if (c) { r = c->stream; } break;
    case 0x706:
        if (c) {
            c->stream = x; c->said = 0; s->ours |= 1 << (x >> 4);
            for (int i = 0; i < 2; i++) { if (&s->cvt[i] != c && x >> 4 && s->cvt[i].stream >> 4 == x >> 4) { ERR("stream %u at two converters", x >> 4); } }
        }
        break;
    case 0x2: if (c) { c->fmt = x; } break;
    case 0xa: if (c) { r = c->fmt; } break;
    case 0x70d: if (c) { c->digi = x; } break;
    case 0x70e: case 0x735: case 0xf35: break;
    case 0x72d: if (c) { c->count = x; } break;
    case 0x730: if (p) { p->at = x & 31; } break;
    case 0x731: if (p) { p->dip[p->at] = x; p->at = (p->at + 1) & 31; } break;
    case 0x732:
        if (p) {
            p->xmit = x;
            if (x) {
                uint8_t sum = 0;
                bool dp = p->dip[1] == 0x1b;
                for (int i = 0; i < 14; i++) { sum += p->dip[i]; }
                if (p->dip[0] != 0x84) { ERR("socket %u: that is not an audio infoframe (%02x)", nid, p->dip[0]); }
                else if (dp != s->dp) { ERR("socket %u: infoframe for %s", nid, dp ? "DisplayPort" : "HDMI"); }
                else if (!dp && sum) { ERR("socket %u: checksum of the infoframe is off by %u", nid, sum); }
                else if (p->dip[dp ? 3 : 4] != 1) { ERR("socket %u: infoframe for %u channels", nid, p->dip[dp ? 3 : 4] + 1); }
            }
        }
        break;
    case 0x734: if (p) { p->slot[x & 7] = x >> 4; } break;
    case 0x771: case 0x772: if (!amd(s)) { ERR("verb %x is AMD's", verb); } break;
    case 0xf20: r = 0x10ec1234; break;
    default: ERR("node %u: verb %x (%x)", nid, verb, x); break;
    }
    hda_codec_response(hda, true, r);
}

/* 10 ms of sound for every converter that has a stream */
static void tick(void *opaque)
{
    TestHdmi *s = opaque;
    uint8_t b[1920];

    timer_mod(s->timer, qemu_clock_get_ms(QEMU_CLOCK_VIRTUAL) + 10);
    for (int t = 1; t < 16; t++) {
        if (s->ours >> t & 1 && s->running[t] && (!s->power || (s->cvt[0].stream >> 4 != t && s->cvt[1].stream >> 4 != t))) { hda_codec_xfer(&s->hda, t, true, b, sizeof(b)); }
    }
    if (!s->power) { return; }
    for (int i = 0; i < 2; i++) {
        Cvt *c = &s->cvt[i];
        int n = 0;
        if (!(c->stream >> 4) || !s->running[c->stream >> 4]) { continue; }
        if (!hda_codec_xfer(&s->hda, c->stream >> 4, true, b, sizeof(b))) { continue; }
        for (int k = 0; k < 3; k++) {
            Pin *p = &s->pin[k];
            if (p->sel != i || !(p->ctl & 0x40)) { continue; }
            n++;
            if (!(s->there >> k & 1)) { continue; }
            const char *bad = s->ps || c->ps || p->ps ? "something has no power" : c->fmt != 0x11 ? "not 48000 Hz, 16 bits, stereo" : !(c->digi & 1) ? "the converter is not on"
                : c->digi & 2 ? "not marked as samples" : c->count != 1 ? "not two channels" : !p->amp ? "the socket is mute" : !amd(s) && p->xmit != 0xc0 ? "no infoframe" : NULL;
            if (bad) { if (!c->said++) { ERR("socket %d plays, but %s", k + 5, bad); } continue; }
            if (!p->f && s->out) { char *f = g_strdup_printf("%s%d", s->out, k + 5); p->f = fopen(f, "wb"); g_free(f); }
            if (!p->bytes) { SAY("socket %d plays from converter %d, stream %u", k + 5, i + 3, c->stream >> 4); }
            p->bytes += sizeof(b);
            if (p->f) { fwrite(b, 1, sizeof(b), p->f); fflush(p->f); }
        }
        if (n > 1) { ERR("%d sockets play the same", n); }
    }
}

static void stream(HDACodecDevice *hda, uint32_t nr, bool running, bool output)
{
    TestHdmi *s = TESTHDMI(hda);
    if (output && nr < 16) { s->running[nr] = running; }
}

static void realize(HDACodecDevice *hda, Error **errp)
{
    TestHdmi *s = TESTHDMI(hda);
    forget(s);
    s->timer = timer_new_ms(QEMU_CLOCK_VIRTUAL, tick, s);
    timer_mod(s->timer, qemu_clock_get_ms(QEMU_CLOCK_VIRTUAL) + 10);
}
static void unrealize(HDACodecDevice *hda) { timer_free(TESTHDMI(hda)->timer); }
static void reset(DeviceState *dev) { forget(TESTHDMI(dev)); }

static void there_get(Object *o, Visitor *v, const char *name, void *opaque, Error **errp) { visit_type_uint32(v, name, &TESTHDMI(o)->there, errp); }
static void there_set(Object *o, Visitor *v, const char *name, void *opaque, Error **errp)
{
    if (visit_type_uint32(v, name, &TESTHDMI(o)->there, errp)) { SAY("displays: %x", TESTHDMI(o)->there); }
}
static bool power_get(Object *o, Error **errp) { return TESTHDMI(o)->power; }
static void power_set(Object *o, bool on, Error **errp) { TestHdmi *s = TESTHDMI(o); if (s->power != on) { forget(s); } s->power = on; }

static void instance_init(Object *o)
{
    TESTHDMI(o)->power = true;
    TESTHDMI(o)->there = 1;
    object_property_add(o, "there", "uint32", there_get, there_set, NULL, NULL);
    object_property_add_bool(o, "power", power_get, power_set);
}

static const Property props[] = {
    DEFINE_PROP_STRING("out", TestHdmi, out),
    DEFINE_PROP_UINT32("vid", TestHdmi, vid, 0x10de0084),
    DEFINE_PROP_BOOL("dp", TestHdmi, dp, false),
};

static void class_init(ObjectClass *klass, const void *data)
{
    DeviceClass *dc = DEVICE_CLASS(klass);
    HDACodecDeviceClass *k = HDA_CODEC_DEVICE_CLASS(klass);
    k->init = realize;
    k->exit = unrealize;
    k->command = command;
    k->stream = stream;
    dc->desc = "HDMI codec for tests";
    device_class_set_legacy_reset(dc, reset);
    device_class_set_props(dc, props);
}
static const TypeInfo info = { .name = TYPE_TESTHDMI, .parent = TYPE_HDA_CODEC_DEVICE, .instance_size = sizeof(TestHdmi), .instance_init = instance_init, .class_init = class_init };
static void register_types(void) { type_register_static(&info); }
type_init(register_types)
