/* usb-testkbd: a USB keyboard with lamps and faults, for tests.
 *
 * Not part of QEMU; built like dev-testcam.c (docs/testing.md). It presses and
 * releases the left Shift key twice a second and prints what its lamps show.
 *   fail=N   the first N control transfers end in a transaction error, as with
 *            a plug that is not all the way in or a device that starts slowly
 *   ioerr=N  so does every Nth transfer of the interrupt endpoint, which halts it
 *   stall=N  the same with a stall
 */
#include "qemu/osdep.h"
#include "qemu/module.h"
#include "qemu/timer.h"
#include "hw/core/qdev-properties.h"
#include "hw/usb/usb.h"
#include "desc.h"
#include "qom/object.h"

#define TYPE_TESTKBD "usb-testkbd"
OBJECT_DECLARE_SIMPLE_TYPE(TestKbd, TESTKBD)
struct TestKbd {
    USBDevice dev;
    QEMUTimer *t;
    USBEndpoint *ep;
    uint32_t fail, ioerr, stall, polls, presses;
    int lamps;
    bool down, news;
};

static const uint8_t report[] = {
    0x05, 0x01, 0x09, 0x06, 0xa1, 0x01, 0x75, 0x01, 0x95, 0x08, 0x05, 0x07, 0x19, 0xe0, 0x29, 0xe7, 0x15, 0x00, 0x25, 0x01, 0x81, 0x02,
    0x95, 0x01, 0x75, 0x08, 0x81, 0x01, 0x95, 0x05, 0x75, 0x01, 0x05, 0x08, 0x19, 0x01, 0x29, 0x05, 0x91, 0x02, 0x95, 0x01, 0x75, 0x03, 0x91, 0x01,
    0x95, 0x06, 0x75, 0x08, 0x15, 0x00, 0x25, 0xff, 0x05, 0x07, 0x19, 0x00, 0x29, 0xff, 0x81, 0x00, 0xc0 };
static const USBDescStrings strings = { [1] = "FreeTNU", [2] = "Test Keyboard" };
static const USBDescIface iface = { .bInterfaceNumber = 0, .bNumEndpoints = 1, .bInterfaceClass = USB_CLASS_HID, .bInterfaceSubClass = 1, .bInterfaceProtocol = 1,
    .ndesc = 1, .descs = (USBDescOther[]) { { .data = (uint8_t[]) { 9, 0x21, 0x11, 0x01, 0, 1, 0x22, sizeof(report), 0 } } },
    .eps = (USBDescEndpoint[]) { { .bEndpointAddress = 0x81, .bmAttributes = 3, .wMaxPacketSize = 8, .bInterval = 10 } } };
static const USBDescDevice device = { .bcdUSB = 0x0110, .bMaxPacketSize0 = 8, .bNumConfigurations = 1,
    .confs = (USBDescConfig[]) { { .bNumInterfaces = 1, .bConfigurationValue = 1, .bmAttributes = 0xa0, .bMaxPower = 50, .nif = 1, .ifs = &iface } } };
static const USBDesc desc = { .id = { .idVendor = 0x46f4, .idProduct = 0x0cb0, .bcdDevice = 1, .iManufacturer = 1, .iProduct = 2 }, .full = &device, .str = strings };

static void kbd_tick(void *o)
{
    TestKbd *s = o;
    s->down = !s->down;
    s->news = true;
    s->presses += s->down;
    if (s->ep) { usb_wakeup(s->ep, 0); }
    timer_mod(s->t, qemu_clock_get_ms(QEMU_CLOCK_VIRTUAL) + 250);
}

static void kbd_control(USBDevice *dev, USBPacket *p, int request, int value, int index, int length, uint8_t *data)
{
    TestKbd *s = TESTKBD(dev);
    /* (the address is the controller's business: it must work for the port to be usable) */
    if (s->fail && request != (DeviceOutRequest | USB_REQ_SET_ADDRESS)) { s->fail--; p->status = USB_RET_IOERROR; return; }
    if (request == (InterfaceRequest | USB_REQ_GET_DESCRIPTOR) && value >> 8 == 0x22) {
        memcpy(data, report, MIN(length, sizeof(report))); p->actual_length = MIN(length, sizeof(report)); return;
    }
    if (usb_desc_handle_control(dev, p, request, value, index, length, data) >= 0) { return; }
    switch (request) {
    case ClassInterfaceOutRequest | 0x09:
        if (length >= 1 && value >> 8 == 2 && data[0] != s->lamps) { s->lamps = data[0]; fprintf(stderr, "kbd %s: lamps %d\n", dev->qdev.id ? dev->qdev.id : "?", s->lamps); }
        return;
    case ClassInterfaceOutRequest | 0x0a: case ClassInterfaceOutRequest | 0x0b: return; /* idle, protocol */
    }
    p->status = USB_RET_STALL;
}

static void kbd_data(USBDevice *dev, USBPacket *p)
{
    TestKbd *s = TESTKBD(dev);
    uint8_t r[8] = { 0 };
    if (!s->news) { p->status = USB_RET_NAK; return; }
    s->polls++;
    if (s->ioerr && s->polls % s->ioerr == 0) { p->status = USB_RET_IOERROR; return; }
    if (s->stall && s->polls % s->stall == 0) { p->status = USB_RET_STALL; return; }
    s->news = false;
    if (s->down) { r[0] = 0x02; }
    usb_packet_copy(p, r, MIN(p->iov.size, 8));
}

static void kbd_realize(USBDevice *dev, Error **errp)
{
    TestKbd *s = TESTKBD(dev);
    dev->usb_desc = &desc;
    usb_desc_init(dev);
    s->lamps = -1;
    s->ep = usb_ep_get(dev, USB_TOKEN_IN, 1);
    s->t = timer_new_ms(QEMU_CLOCK_VIRTUAL, kbd_tick, s);
    timer_mod(s->t, qemu_clock_get_ms(QEMU_CLOCK_VIRTUAL) + 1000);
}
static void kbd_unrealize(USBDevice *dev) { timer_free(TESTKBD(dev)->t); }

static const Property kbd_props[] = { DEFINE_PROP_UINT32("fail", TestKbd, fail, 0), DEFINE_PROP_UINT32("ioerr", TestKbd, ioerr, 0), DEFINE_PROP_UINT32("stall", TestKbd, stall, 0) };
static void kbd_class_init(ObjectClass *klass, const void *data)
{
    USBDeviceClass *uc = USB_DEVICE_CLASS(klass);
    uc->product_desc = "Test Keyboard"; uc->realize = kbd_realize; uc->unrealize = kbd_unrealize;
    uc->handle_attach = usb_desc_attach; uc->handle_control = kbd_control; uc->handle_data = kbd_data;
    device_class_set_props(DEVICE_CLASS(klass), kbd_props);
}
static const TypeInfo kbd_info = { .name = TYPE_TESTKBD, .parent = TYPE_USB_DEVICE, .instance_size = sizeof(TestKbd), .class_init = kbd_class_init };
static void kbd_register(void) { type_register_static(&kbd_info); }
type_init(kbd_register)
