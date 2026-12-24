/*
 * testpad: a HID-over-I2C Precision Touchpad behind Intel's LPSS I2C
 * controller (Synopsys DesignWare, PCI 8086:a0e9 as in Tiger Lake), for the
 * tests of FreeTNU's touchpad driver. The ACPI side is tests/qemu/ssdt.py.
 *
 * It is as unhelpful as real ones: the controller starts in reset, the pad is
 * asleep and does not acknowledge the first transfer, goes back to sleep with
 * the reset command and whenever nobody touches it, and it stays a mouse
 * until the certification blob has been read. A finger moves in a cycle of
 * ten seconds: 0-1 s one finger, 2-3 s two, 4 s a tap, 6 s a click with three.
 *
 * What the driver does wrong is reported on standard error as "pad: ERROR".
 *
 * SPDX-License-Identifier: GPL-2.0-or-later
 */
#include "qemu/osdep.h"
#include "qemu/timer.h"
#include "qemu/module.h"
#include "hw/pci/pci_device.h"

#define TYPE_TESTPAD "testpad"
OBJECT_DECLARE_SIMPLE_TYPE(TestPad, TESTPAD)
#define PLOG(...) do { fprintf(stderr, "pad: " __VA_ARGS__); fputc('\n', stderr); } while (0)
#define PERR(...) PLOG("ERROR: " __VA_ARGS__)
#define FIFO 64

struct TestPad {
    PCIDevice pci; MemoryRegion bar;
    uint32_t reg[0x100 / 4], resets, raw, abrt;
    uint8_t rx[FIFO]; int nrx, head;
    bool busy, reading, nack; uint8_t w[600], r[600]; int nw, nr, at;
    /* the pad */
    bool awake, powered, blob, reset_answer; int mode; int64_t t0, last; int down; uint8_t part[2][32]; int parts, len;
    unsigned reports;
};

static const uint8_t rdesc[] = {
    /* mouse, report 1 */
    0x05,1, 0x09,2, 0xa1,1, 0x85,1, 0x09,1, 0xa1,0, 0x05,9, 0x19,1, 0x29,2, 0x15,0, 0x25,1, 0x75,1, 0x95,2, 0x81,2, 0x95,6, 0x81,3,
    0x05,1, 0x09,0x30, 0x09,0x31, 0x15,0x81, 0x25,0x7f, 0x75,8, 0x95,2, 0x81,6, 0xc0, 0xc0,
    /* touch pad, report 4: two fingers in each */
    0x05,0x0d, 0x09,5, 0xa1,1, 0x85,4,
#define FINGER 0x05,0x0d, 0x09,0x22, 0xa1,2, 0x15,0, 0x25,1, 0x09,0x47, 0x09,0x42, 0x95,2, 0x75,1, 0x81,2, 0x95,1, 0x75,4, 0x25,15, 0x09,0x51, 0x81,2, \
    0x75,2, 0x95,1, 0x81,3, 0x05,1, 0x15,0, 0x26,0x80,0x0c, 0x75,16, 0x55,0x0e, 0x65,0x11, 0x09,0x30, 0x35,0, 0x46,0xb0,0x04, 0x95,1, 0x81,2, \
    0x46,0xd0,0x02, 0x26,0x80,0x07, 0x09,0x31, 0x81,2, 0xc0
    FINGER, FINGER,
    0x05,0x0d, 0x55,0x0c, 0x66,1,0x10, 0x47,0xff,0xff,0,0, 0x27,0xff,0xff,0,0, 0x75,16, 0x95,1, 0x09,0x56, 0x81,2,
    0x09,0x54, 0x25,127, 0x95,1, 0x75,8, 0x81,2, 0x05,9, 0x09,1, 0x25,1, 0x75,1, 0x95,1, 0x81,2, 0x95,7, 0x81,3,
    0x05,0x0d, 0x85,5, 0x09,0x55, 0x09,0x59, 0x75,4, 0x95,2, 0x25,15, 0xb1,2,
    0x06,0,0xff, 0x85,6, 0x09,0xc5, 0x15,0, 0x26,0xff,0, 0x75,8, 0x96,0,1, 0xb1,2, 0xc0,
    /* configuration */
    0x05,0x0d, 0x09,0x0e, 0xa1,1, 0x85,3, 0x09,0x22, 0xa1,2, 0x09,0x52, 0x15,0, 0x25,10, 0x75,8, 0x95,1, 0xb1,2, 0xc0,
    0x09,0x22, 0xa1,0, 0x85,7, 0x09,0x57, 0x09,0x58, 0x75,1, 0x95,2, 0x25,1, 0xb1,2, 0x95,6, 0xb1,3, 0xc0, 0xc0,
};

static int64_t now_ms(void) { return qemu_clock_get_ms(QEMU_CLOCK_VIRTUAL); }

/* which fingers are down at `t` ms of the cycle */
static int fingers(int t) { return t < 1000 ? 1 : t >= 2000 && t < 3000 ? 2 : t >= 4000 && t < 4080 ? 1 : t >= 6000 && t < 6300 ? 3 : 0; }

static void frame(TestPad *s)
{
    int t = (now_ms() - s->t0) % 10000, n = fingers(t), all = MAX(n, s->down);
    s->parts = s->at = 0; s->len = 0;
    if (!all || now_ms() - s->last < 8) return;
    s->last = now_ms();
    for (int p = 0; p * 2 < all; p++) {
        uint8_t *b = s->part[s->parts++]; memset(b, 0, 32);
        b[2] = 4;
        for (int f = 0; f < 2 && p * 2 + f < all; f++) {
            int i = p * 2 + f; uint8_t *q = b + 3 + 5 * f;
            q[0] = 1 | (i < n) << 1 | i << 2;
            stw_le_p(q + 1, 600 + i * 500 + (t % 1000)); stw_le_p(q + 3, 500 + (t % 1000) / 2);
        }
        stw_le_p(b + 13, t * 10); b[15] = p ? 0 : all; b[16] = t >= 6000 && t < 6300 && n;
        stw_le_p(b, 17);
    }
    s->down = n;
}

/* What the pad answers to a read, for the bytes written before it. */
static void answer(TestPad *s)
{
    memset(s->r, 0, sizeof s->r); s->nr = s->at = 0;
    int reg = s->nw >= 2 ? lduw_le_p(s->w) : 3;
    if (s->nw == 0) reg = 3;
    if (reg == 1) {
        uint16_t d[15] = { 30, 0x100, sizeof rdesc, 2, 3, 32, 4, 0, 5, 6, 0x04f3, 0x3134, 1, 0, 0 };
        for (int i = 0; i < 15; i++) stw_le_p(s->r + 2 * i, d[i]);
        s->nr = 30;
    } else if (reg == 2) { memcpy(s->r, rdesc, sizeof rdesc); s->nr = sizeof rdesc;
    } else if (reg == 3) {
        if (s->reset_answer) { s->reset_answer = false; return; }
        if (s->mode != 3) return;
        static int part;
        if (part >= s->parts) { frame(s); part = 0; }
        if (part < s->parts) { memcpy(s->r, s->part[part++], 32); s->nr = 17; if (!(++s->reports % 100)) PLOG("%u reports read", s->reports); }
    } else if (reg == 5 && s->nw >= 6 && s->w[3] == 2) {
        int id = s->w[2] & 15;
        if (s->w[2] >> 4 != 3 || lduw_le_p(s->w + 4) != 6) PERR("GET_REPORT %02x, data register %x", s->w[2], lduw_le_p(s->w + 4));
        int n = id == 5 ? 1 : id == 6 ? 256 : 0;
        if (!n) { PERR("feature report %d does not exist", id); return; }
        stw_le_p(s->r, n + 3); s->r[2] = id; s->nr = n + 3;
        if (id == 5) s->r[3] = 5; else { s->blob = true; memset(s->r + 3, 0xa5, n); }
    } else PERR("read of register %x after %d bytes", reg, s->nw);
}

static void command(TestPad *s)
{
    if (s->nw < 4 || lduw_le_p(s->w) != 5) { PERR("write of %d bytes to register %x", s->nw, s->nw > 1 ? lduw_le_p(s->w) : -1); return; }
    switch (s->w[3]) {
    case 1: PLOG("reset"); s->mode = 0; s->blob = false; s->reset_answer = true; s->powered = false; break;
    case 8: s->powered = !(s->w[2] & 3); PLOG("power %s", s->powered ? "on" : "off"); break;
    case 3: {
        int id = s->w[2] & 15, len = s->nw >= 8 ? lduw_le_p(s->w + 6) : 0;
        if (s->w[2] >> 4 != 3 || lduw_le_p(s->w + 4) != 6 || len != s->nw - 6 || s->w[8] != id) PERR("SET_REPORT %02x of %d bytes, length %d, id %d", s->w[2], s->nw, len, s->w[8]);
        if (id == 3) {
            if (!s->blob) PERR("input mode before the blob: still a mouse");
            else { s->mode = s->w[9]; s->t0 = now_ms(); PLOG("input mode %d", s->mode); }
        } else if (id == 7) PLOG("surface and button switches %x", s->w[9]);
        break; }
    default: PERR("command %d", s->w[3]);
    }
}

static void data_cmd(TestPad *s, uint32_t v)
{
    if (!(s->reg[0x6c / 4] & 1)) { PERR("data while the controller is off"); return; }
    if (s->raw & 0x40) return;                                  /* aborted: flushed until it is cleared */
    if (!s->busy) {
        bool idle = s->mode == 3 && !fingers((now_ms() - s->t0) % 10000) && !s->down;
        s->busy = true; s->reading = false; s->nw = 0;
        s->nack = (s->reg[1] & 0x3ff) != 0x15 || !s->awake || (idle && (v & 0x100));
        s->awake = true;
        if (s->nack) { s->busy = false; s->raw |= 0x40; s->abrt = 1; return; }
    }
    if (v & 0x100) {
        if (!s->reading) {
            if (s->nw && !(v & 0x400)) PERR("no repeated start between write and read");
            s->reading = true;
            if (!s->powered && s->nw && lduw_le_p(s->w) == 2) PERR("report descriptor read while the pad sleeps");
            answer(s);
        }
        if (s->nrx == FIFO) { PERR("receive FIFO overrun"); return; }
        s->rx[(s->head + s->nrx++) % FIFO] = s->at < s->nr ? s->r[s->at] : 0; s->at++;
    } else if (s->nw < sizeof s->w) s->w[s->nw++] = v;
    if (v & 0x200) { if (!s->reading) command(s); s->busy = false; s->raw |= 0x200; }
}

static uint64_t pad_read(void *op, hwaddr a, unsigned size)
{
    TestPad *s = op;
    if (a == 0x204) return s->resets;
    if ((s->resets & 3) != 3) { PERR("read of %x in reset", (int)a); return 0; }
    switch (a) {
    case 0x10: { if (!s->nrx) { PERR("receive FIFO empty"); return 0; } uint8_t b = s->rx[s->head]; s->head = (s->head + 1) % FIFO; s->nrx--; return b; }
    case 0x34: return s->raw;
    case 0x40: s->raw = 0; s->abrt = 0; return 0;
    case 0x54: s->raw &= ~0x40; s->abrt = 0; return 0;
    case 0x60: s->raw &= ~0x200; return 0;
    case 0x70: return 6; case 0x74: return 0; case 0x78: return s->nrx;
    case 0x80: return s->abrt; case 0x9c: return s->reg[0x6c / 4] & 1;
    case 0xf4: return (FIFO - 1) << 16 | (FIFO - 1) << 8; case 0xfc: return 0x44570140;
    }
    return a < 0x100 ? s->reg[a / 4] : 0;
}

static void pad_write(void *op, hwaddr a, uint64_t v, unsigned size)
{
    TestPad *s = op;
    if (a == 0x204) { s->resets = v; return; }
    if ((s->resets & 3) != 3) { PERR("write of %x in reset", (int)a); return; }
    if (a == 0x10) { data_cmd(s, v); return; }
    if (a == 0x6c && !(v & 1)) { s->nrx = 0; s->busy = false; s->raw = 0; }
    if (a < 0x28 && a != 0x10 && (s->reg[0x6c / 4] & 1)) PERR("register %x written while the controller is on", (int)a);
    if (a < 0x100) s->reg[a / 4] = v;
}

static const MemoryRegionOps pad_ops = { .read = pad_read, .write = pad_write, .endianness = DEVICE_LITTLE_ENDIAN, .valid = { 4, 4 } };

static void pad_realize(PCIDevice *pci, Error **errp)
{
    TestPad *s = TESTPAD(pci);
    memory_region_init_io(&s->bar, OBJECT(s), &pad_ops, s, "testpad", 0x1000);
    pci_register_bar(pci, 0, PCI_BASE_ADDRESS_SPACE_MEMORY | PCI_BASE_ADDRESS_MEM_TYPE_64, &s->bar);
}
static void pad_reset(DeviceState *d) { TestPad *s = TESTPAD(d); s->resets = s->raw = s->nrx = 0; s->busy = s->awake = s->powered = s->blob = false; s->mode = 0; memset(s->reg, 0, sizeof s->reg); }
static void pad_class_init(ObjectClass *klass, const void *data)
{
    PCIDeviceClass *k = PCI_DEVICE_CLASS(klass);
    k->realize = pad_realize; k->vendor_id = 0x8086; k->device_id = 0xa0e9; k->class_id = 0x0c80;
    device_class_set_legacy_reset(DEVICE_CLASS(klass), pad_reset);
}
static const TypeInfo pad_info = { .name = TYPE_TESTPAD, .parent = TYPE_PCI_DEVICE, .instance_size = sizeof(TestPad), .class_init = pad_class_init,
    .interfaces = (const InterfaceInfo[]) { { INTERFACE_CONVENTIONAL_PCI_DEVICE }, { } } };
static void pad_register(void) { type_register_static(&pad_info); }
type_init(pad_register)
