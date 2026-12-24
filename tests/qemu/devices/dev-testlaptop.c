/*
 * testlaptop: a battery, the mains, a lid and what an ASUS laptop switches
 * by WMI (charge limit, power profile, keyboard light), as eight 32-bit
 * ports for the ACPI table of tests/qemu/ssdt-laptop.py. The values are
 * properties that the monitor changes while the machine runs:
 *
 *	qom-set /machine/peripheral/lap charge 23000
 *
 * What the system sets is reported on standard error ("laptop: ...").
 *
 * SPDX-License-Identifier: GPL-2.0-or-later
 */
#include "qemu/osdep.h"
#include "qemu/module.h"
#include "hw/isa/isa.h"
#include "hw/core/qdev-properties.h"

#define TYPE_TESTLAPTOP "testlaptop"
OBJECT_DECLARE_SIMPLE_TYPE(TestLaptop, TESTLAPTOP)
enum { STATE, RATE, CHARGE, VOLTAGE, MAINS, LIMIT, PROFILE, LIGHT_LID, REGS };
static const char *const names[REGS] = { "state", "rate", "charge", "voltage", "mains", "limit", "profile", "light" };

struct TestLaptop { ISADevice isa; MemoryRegion io; uint32_t r[REGS]; };

static uint64_t lap_read(void *op, hwaddr a, unsigned size) { return ((TestLaptop *)op)->r[(a / 4) % REGS]; }
static void lap_write(void *op, hwaddr a, uint64_t v, unsigned size)
{
    TestLaptop *s = op;
    int i = (a / 4) % REGS;
    if (i < LIMIT) { fprintf(stderr, "laptop: ERROR: %s written\n", names[i]); return; }
    s->r[i] = v;
    fprintf(stderr, "laptop: %s %u\n", names[i], (unsigned)v);
}
static const MemoryRegionOps lap_ops = { .read = lap_read, .write = lap_write, .endianness = DEVICE_LITTLE_ENDIAN, .valid = { 4, 4 }, .impl = { 4, 4 } };

static void lap_realize(DeviceState *d, Error **errp)
{
    TestLaptop *s = TESTLAPTOP(d);
    memory_region_init_io(&s->io, OBJECT(s), &lap_ops, s, "testlaptop", REGS * 4);
    isa_register_ioport(ISA_DEVICE(d), &s->io, 0x5c0);
}
static void lap_init(Object *o)
{
    /* half full, on battery, the lid open (bit 8 of the last) */
    static const uint32_t first[REGS] = { 1, 9000, 25000, 11400, 0, 100, 0, 0x101 };
    TestLaptop *s = TESTLAPTOP(o);
    for (int i = 0; i < REGS; i++) {
        s->r[i] = first[i];
        object_property_add_uint32_ptr(o, names[i], &s->r[i], OBJ_PROP_FLAG_READWRITE);
    }
}
static void lap_class_init(ObjectClass *k, const void *data) { DEVICE_CLASS(k)->realize = lap_realize; DEVICE_CLASS(k)->user_creatable = true; }
static const TypeInfo lap_info = { .name = TYPE_TESTLAPTOP, .parent = TYPE_ISA_DEVICE, .instance_size = sizeof(TestLaptop), .instance_init = lap_init, .class_init = lap_class_init };
static void lap_register(void) { type_register_static(&lap_info); }
type_init(lap_register)
