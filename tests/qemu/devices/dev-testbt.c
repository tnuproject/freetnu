/* usb-testbt: a Bluetooth controller on USB for tests, whose radio is a program.
 *
 * Not part of QEMU; built like dev-testcam.c (docs/testing.md). Commands and
 * data go out on `chardev` as H4 packets (a type byte, then the packet), and
 * what comes in the same way goes to the guest: events (4) on the interrupt
 * endpoint, data (2) on the bulk one. tests/qemu/btsim.py is the other end.
 * vid/pid make it look like a certain chip. An event of type 0x84 goes to the
 * bulk endpoint, as from Intel's boot loader.
 */
#include "qemu/osdep.h"
#include "qapi/error.h"
#include "qemu/module.h"
#include "chardev/char-fe.h"
#include "hw/core/qdev-properties.h"
#include "hw/core/qdev-properties-system.h"
#include "hw/usb/usb.h"
#include "desc.h"
#include "qom/object.h"

#define TYPE_TESTBT "usb-testbt"
OBJECT_DECLARE_SIMPLE_TYPE(TestBt, TESTBT)

typedef struct { GByteArray *b; guint pos; } Pkt;
struct TestBt {
    USBDevice dev;
    CharFrontend cs;
    uint16_t vid, pid;
    USBDesc desc;
    GByteArray *in;
    GQueue q[2];             /* to the guest: events, data */
    GByteArray *out;         /* a data packet from the guest, until it is whole */
    USBEndpoint *ep[2];
};

static const USBDescStrings strings = { [1] = "FreeTNU", [2] = "Test Bluetooth" };
static const USBDescIface ifaces[] = { { .bInterfaceNumber = 0, .bNumEndpoints = 3, .bInterfaceClass = 0xe0, .bInterfaceSubClass = 1, .bInterfaceProtocol = 1,
    .eps = (USBDescEndpoint[]) {
        { .bEndpointAddress = 0x81, .bmAttributes = 3, .wMaxPacketSize = 64, .bInterval = 1 },
        { .bEndpointAddress = 0x82, .bmAttributes = 2, .wMaxPacketSize = 512 },
        { .bEndpointAddress = 0x02, .bmAttributes = 2, .wMaxPacketSize = 512 } } } };
static const USBDescDevice device = { .bcdUSB = 0x0200, .bDeviceClass = 0xe0, .bDeviceSubClass = 1, .bDeviceProtocol = 1, .bMaxPacketSize0 = 64, .bNumConfigurations = 1,
    .confs = (USBDescConfig[]) { { .bNumInterfaces = 1, .bConfigurationValue = 1, .bmAttributes = 0xc0, .bMaxPower = 50, .nif = 1, .ifs = ifaces } } };

static void to_host(TestBt *s, uint8_t type, const uint8_t *d, int n)
{
    qemu_chr_fe_write_all(&s->cs, &type, 1);
    qemu_chr_fe_write_all(&s->cs, d, n);
}

static int bt_can_read(void *o) { return 4096; }
static void bt_read(void *o, const uint8_t *d, int n)
{
    TestBt *s = o;
    g_byte_array_append(s->in, d, n);
    for (;;) {
        uint8_t *b = s->in->data;
        guint len = s->in->len, need, kind;
        if (len < 5) { return; }
        kind = (b[0] & 0x7f) == 4 ? 0 : 1;
        need = 1 + (kind == 0 ? 2 + b[2] : 4 + (b[3] | b[4] << 8));
        if (len < need) { return; }
        Pkt *p = g_new0(Pkt, 1);
        p->b = g_byte_array_new();
        g_byte_array_append(p->b, b + 1, need - 1);
        if (b[0] & 0x80) { kind = 1; }
        g_byte_array_remove_range(s->in, 0, need);
        g_queue_push_tail(&s->q[kind], p);
        usb_wakeup(s->ep[kind], 0);
    }
}

static void bt_control(USBDevice *dev, USBPacket *p, int request, int value, int index, int length, uint8_t *data)
{
    if (usb_desc_handle_control(dev, p, request, value, index, length, data) >= 0) { return; }
    if (request == ((USB_DIR_OUT | USB_TYPE_CLASS | USB_RECIP_DEVICE) << 8)) { to_host(TESTBT(dev), 1, data, length); return; }
    p->status = USB_RET_STALL;
}

static void bt_data(USBDevice *dev, USBPacket *p)
{
    TestBt *s = TESTBT(dev);
    if (p->pid == USB_TOKEN_OUT) {
        guint8 b[4096];
        size_t n = MIN(p->iov.size, sizeof(b));
        usb_packet_copy(p, b, n);
        /* Intel's boot loader takes commands here: they have no handle */
        if (n >= 3 && s->out->len == 0 && b[0] == 0x09 && b[1] == 0xfc && 3 + b[2] == n) { to_host(s, 1, b, n); return; }
        g_byte_array_append(s->out, b, n);
        while (s->out->len >= 4) {
            guint need = 4 + (s->out->data[2] | s->out->data[3] << 8);
            if (s->out->len < need) { break; }
            to_host(s, 2, s->out->data, need);
            g_byte_array_remove_range(s->out, 0, need);
        }
        return;
    }
    int kind = p->ep->nr == 1 ? 0 : 1;
    Pkt *k = g_queue_peek_head(&s->q[kind]);
    if (!k) { p->status = USB_RET_NAK; return; }
    size_t n = MIN(p->iov.size, k->b->len - k->pos);
    usb_packet_copy(p, k->b->data + k->pos, n);
    k->pos += n;
    /* (a packet that fills its last transfer is not followed by an empty one: real chips differ) */
    if (k->pos >= k->b->len) { g_queue_pop_head(&s->q[kind]); g_byte_array_free(k->b, true); g_free(k); }
}

static void bt_realize(USBDevice *dev, Error **errp)
{
    TestBt *s = TESTBT(dev);
    s->desc = (USBDesc) { .id = { .idVendor = s->vid, .idProduct = s->pid, .bcdDevice = 1, .iManufacturer = 1, .iProduct = 2 }, .full = &device, .high = &device, .str = strings };
    dev->usb_desc = &s->desc;
    usb_desc_init(dev);
    s->in = g_byte_array_new();
    s->out = g_byte_array_new();
    g_queue_init(&s->q[0]); g_queue_init(&s->q[1]);
    s->ep[0] = usb_ep_get(dev, USB_TOKEN_IN, 1);
    s->ep[1] = usb_ep_get(dev, USB_TOKEN_IN, 2);
    qemu_chr_fe_set_handlers(&s->cs, bt_can_read, bt_read, NULL, NULL, s, NULL, true);
}

static const Property bt_props[] = { DEFINE_PROP_CHR("chardev", TestBt, cs), DEFINE_PROP_UINT16("vid", TestBt, vid, 0x46f4), DEFINE_PROP_UINT16("pid", TestBt, pid, 0x0ca4) };

static void bt_class_init(ObjectClass *klass, const void *data)
{
    USBDeviceClass *uc = USB_DEVICE_CLASS(klass);
    uc->product_desc = "Test Bluetooth"; uc->realize = bt_realize;
    uc->handle_attach = usb_desc_attach; uc->handle_control = bt_control; uc->handle_data = bt_data;
    device_class_set_props(DEVICE_CLASS(klass), bt_props);
}
static const TypeInfo bt_info = { .name = TYPE_TESTBT, .parent = TYPE_USB_DEVICE, .instance_size = sizeof(TestBt), .class_init = bt_class_init };
static void bt_register(void) { type_register_static(&bt_info); }
type_init(bt_register)
