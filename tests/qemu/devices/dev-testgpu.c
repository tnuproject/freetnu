/*
 * testgpu: the discrete GPU of a laptop, as far as its power goes. It has the
 * PCI identity and the chip id of an RTX 3050 (GA107), and what makes such a
 * GPU hard to wake:
 *
 * - a supply that ACPI switches: port 0x5e0 (tests/qemu/ssdt-gpu.py makes the
 *   power resource). Without it nobody answers at its address; with it again
 *   it takes 60 ms until somebody does, and its registers are forgotten.
 * - D3hot, out of which it comes with its addresses forgotten too.
 * - a function-level reset.
 *
 * -device pcie-root-port,id=peg,addr=6.0 -device testgpu,bus=peg,id=gpu[,on=off][,intx=off]
 * What happens to it is reported on standard error ("gpu: ...").
 *
 * SPDX-License-Identifier: GPL-2.0-or-later
 */
#include "qemu/osdep.h"
#include "qemu/module.h"
#include "qemu/units.h"
#include "qemu/timer.h"
#include "qapi/error.h"
#include "hw/pci/pci_device.h"
#include "hw/pci/pcie.h"
#include "hw/pci/msi.h"
#include "hw/pci/pci_ids.h"
#include "hw/core/qdev-properties.h"
#include "system/address-spaces.h"

#define TYPE_TESTGPU "testgpu"
OBJECT_DECLARE_SIMPLE_TYPE(TestGpu, TESTGPU)
struct TestGpu {
    PCIDevice pci;
    MemoryRegion regs, fb, sw;
    bool on, intx;                /* the supply */
    int64_t ready;          /* when it answers again */
    uint8_t pm;
    uint32_t switched;
};
#define SAY(...) fprintf(stderr, "gpu: " __VA_ARGS__)

static void put(TestGpu *s, uint32_t o, uint32_t v) { stl_le_p((uint8_t *)memory_region_get_ram_ptr(&s->regs) + o, v); }
static void fill(TestGpu *s)
{
    memset(memory_region_get_ram_ptr(&s->regs), 0, 16 * MiB);
    put(s, 0x0, 0xb77000a1); put(s, 0xa00, 0x177a1000);     /* PMC_BOOT_0, BOOT_42 */
    put(s, 0x88000, 0x25a210de);                            /* its own configuration registers */
    put(s, 0x118128, 0xff); put(s, 0x118234, 0x3ff);        /* its boot program is done */
}
/* the addresses and the command register, as after power on */
static void forget(TestGpu *s)
{
    PCIDevice *d = &s->pci;
    for (int i = 0x10; i < 0x28; i += 4) pci_set_long(d->config + i, i == 0x10 ? 0 : i == 0x14 || i == 0x1c ? 0xc : 0);
    pci_set_word(d->config + PCI_COMMAND, 0);
    pci_default_write_config(d, PCI_COMMAND, 0, 2);
}
static bool answers(TestGpu *s) { return s->on && qemu_clock_get_ms(QEMU_CLOCK_VIRTUAL) >= s->ready; }

static uint32_t gpu_config_read(PCIDevice *d, uint32_t a, int l)
{
    if (!answers(TESTGPU(d))) return ~0u >> (32 - 8 * l);
    return pci_default_read_config(d, a, l);
}
static void gpu_config_write(PCIDevice *d, uint32_t a, uint32_t v, int l)
{
    TestGpu *s = TESTGPU(d);
    int was, is;

    if (!answers(s)) { SAY("ERROR: register %#x written while it does not answer\n", a); return; }
    if (d->config[s->pm + PCI_PM_CTRL] & 3 && !ranges_overlap(a, l, s->pm + PCI_PM_CTRL, 2)) { SAY("ERROR: register %#x written in D3hot\n", a); return; }
    was = d->config[s->pm + PCI_PM_CTRL] & 3;
    pci_default_write_config(d, a, v, l);
    pcie_cap_flr_write_config(d, a, v, l);
    is = d->config[s->pm + PCI_PM_CTRL] & 3;
    if (was != is) { SAY("D%d to D%d\n", was, is); if (is == 0) { forget(s); fill(s); } }
}

static uint64_t sw_read(void *op, hwaddr a, unsigned size) { return ((TestGpu *)op)->on; }
static void sw_write(void *op, hwaddr a, uint64_t v, unsigned size)
{
    TestGpu *s = op;
    if (s->on == (v & 1)) return;
    s->on = v & 1;
    s->switched++;
    SAY("supply %s\n", s->on ? "on" : "off");
    s->pci.config[s->pm + PCI_PM_CTRL] &= ~3;
    forget(s);
    fill(s);
    if (s->on) s->ready = qemu_clock_get_ms(QEMU_CLOCK_VIRTUAL) + 60;
}
static const MemoryRegionOps sw_ops = { .read = sw_read, .write = sw_write, .endianness = DEVICE_LITTLE_ENDIAN, .valid = { 1, 4 } };

static void gpu_reset(DeviceState *d) { TestGpu *s = TESTGPU(d); if (memory_region_size(&s->regs)) fill(s); SAY("reset\n"); }
static void gpu_realize(PCIDevice *d, Error **errp)
{
    TestGpu *s = TESTGPU(d);

    if (!memory_region_init_ram(&s->regs, OBJECT(s), "gpu-regs", 16 * MiB, errp) || !memory_region_init_ram(&s->fb, OBJECT(s), "gpu-fb", 256 * MiB, errp)) return;
    pci_register_bar(d, 0, PCI_BASE_ADDRESS_SPACE_MEMORY, &s->regs);
    pci_register_bar(d, 1, PCI_BASE_ADDRESS_SPACE_MEMORY | PCI_BASE_ADDRESS_MEM_TYPE_64 | PCI_BASE_ADDRESS_MEM_PREFETCH, &s->fb);
    pci_config_set_interrupt_pin(d->config, s->intx ? 1 : 0);
    if (pcie_endpoint_cap_init(d, 0x78) < 0) { error_setg(errp, "testgpu wants a PCI Express port"); return; }
    s->pm = 0x60;
    if (pci_pm_init(d, s->pm, errp) < 0) return;
    pci_set_word(d->config + s->pm + PCI_PM_PMC, 3);
    pci_set_word(d->wmask + s->pm + PCI_PM_CTRL, PCI_PM_CTRL_STATE_MASK);
    pcie_cap_flr_init(d);
    if (msi_init(d, 0x68, 1, true, false, errp) < 0) return;
    /* an extended capability at 0x100, to see that these registers are read */
    pcie_dev_ser_num_init(d, 0x100, 0x25a2);
    fill(s);
    memory_region_init_io(&s->sw, OBJECT(s), &sw_ops, s, "gpu-supply", 4);
    memory_region_add_subregion(get_system_io(), 0x5e0, &s->sw);
}
static void gpu_exit(PCIDevice *d) { memory_region_del_subregion(get_system_io(), &TESTGPU(d)->sw); }
static const Property gpu_props[] = { DEFINE_PROP_BOOL("on", TestGpu, on, true), DEFINE_PROP_BOOL("intx", TestGpu, intx, true) };
static void gpu_class(ObjectClass *k, const void *data)
{
    PCIDeviceClass *p = PCI_DEVICE_CLASS(k);
    DeviceClass *c = DEVICE_CLASS(k);
    p->realize = gpu_realize; p->exit = gpu_exit;
    p->config_read = gpu_config_read; p->config_write = gpu_config_write;
    p->vendor_id = 0x10de; p->device_id = 0x25a2; p->revision = 0xa1; p->class_id = PCI_CLASS_DISPLAY_3D;
    p->subsystem_vendor_id = 0x1043; p->subsystem_id = 0x1c2d;
    device_class_set_legacy_reset(c, gpu_reset);
    device_class_set_props(c, gpu_props);
}
static const TypeInfo gpu_type = {
    .name = TYPE_TESTGPU, .parent = TYPE_PCI_DEVICE, .instance_size = sizeof(TestGpu), .class_init = gpu_class,
    .interfaces = (const InterfaceInfo[]) { { INTERFACE_PCIE_DEVICE }, { } },
};
static void gpu_register(void) { type_register_static(&gpu_type); }
type_init(gpu_register)
