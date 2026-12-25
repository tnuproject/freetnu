/* usb-testaudio: a USB Audio Class 2.0 headset for tests, high speed.
 *
 * Not part of QEMU. To build one with it (docs/testing.md): copy the file to
 * hw/usb/, add it to hw/usb/meson.build beside dev-wacom.c, build.
 *
 * Interface 1 plays 24-bit stereo with a clock of its own, ppm=N parts per
 * million off, which it tells through a feedback endpoint; what it gets is
 * written to out=FILE. Interface 2 records one channel of 16 bits: a sine of
 * 500 Hz. The clock can be set to 44.1, 48 and 96 kHz. Interface 3 has the
 * buttons for the volume (pressed with the property "button" of qom-set: 1 up, 2 down).
 */
#include "qemu/osdep.h"
#include "qapi/error.h"
#include "qemu/module.h"
#include "qemu/timer.h"
#include "hw/core/qdev-properties.h"
#include "hw/usb/usb.h"
#include "migration/vmstate.h"
#include "desc.h"
#include "qom/object.h"
#include "qapi/visitor.h"
#include <math.h>

#define TYPE_TESTAUDIO "usb-testaudio"
OBJECT_DECLARE_SIMPLE_TYPE(TestAudio, TESTAUDIO)

struct TestAudio {
    USBDevice dev;
    char *out; FILE *f;
    int32_t ppm;
    uint32_t rate; int alt[3];
    uint8_t mute[2]; int16_t vol[2];
    double rest; uint64_t frames, packets, bad;
    uint32_t button; uint8_t sent; USBEndpoint *intr;
};

#define W16(v) (v) & 255, (v) >> 8 & 255
#define W32(v) W16((v) & 0xffff), W16((uint32_t)(v) >> 16)
#define D(...) { .data = (uint8_t[]) { __VA_ARGS__ } }

enum { S_MAN = 1, S_PROD, S_SER };
static const USBDescStrings strings = { [S_MAN] = "FreeTNU", [S_PROD] = "Test Headset", [S_SER] = "1" };
static const uint8_t report[] = { 0x05, 0x0c, 0x09, 0x01, 0xa1, 0x01, 0x15, 0x00, 0x25, 0x01, 0x09, 0xe9, 0x09, 0xea, 0x75, 0x01, 0x95, 0x02, 0x81, 0x02, 0x95, 0x06, 0x81, 0x01, 0xc0 };

static const USBDescIface ifaces[] = {
    { .bInterfaceNumber = 0, .bNumEndpoints = 0, .bInterfaceClass = 1, .bInterfaceSubClass = 1, .bInterfaceProtocol = 0x20,
      .ndesc = 8, .descs = (USBDescOther[]) {
        D(9, 0x24, 1, W16(0x0200), 4, W16(9 + 8 + 17 + 18 + 12 + 17 + 14 + 12), 0),
        D(8, 0x24, 0x0a, 1, 3, 7, 0, 0),
        D(17, 0x24, 2, 2, W16(0x0101), 0, 1, 2, W32(3), 0, W16(0), 0),
        D(18, 0x24, 6, 3, 2, W32(0x0f), W32(0), W32(0), 0),
        D(12, 0x24, 3, 4, W16(0x0302), 0, 3, 1, W16(0), 0),
        D(17, 0x24, 2, 5, W16(0x0201), 0, 1, 1, W32(0), 0, W16(0), 0),
        D(14, 0x24, 6, 6, 5, W32(0x0f), W32(0), 0),
        D(12, 0x24, 3, 7, W16(0x0101), 0, 6, 1, W16(0), 0) } },
    { .bInterfaceNumber = 1, .bAlternateSetting = 0, .bNumEndpoints = 0, .bInterfaceClass = 1, .bInterfaceSubClass = 2, .bInterfaceProtocol = 0x20 },
    { .bInterfaceNumber = 1, .bAlternateSetting = 1, .bNumEndpoints = 2, .bInterfaceClass = 1, .bInterfaceSubClass = 2, .bInterfaceProtocol = 0x20,
      .ndesc = 2, .descs = (USBDescOther[]) {
        D(16, 0x24, 1, 2, 0, 1, W32(1), 2, W32(3), 0),
        D(6, 0x24, 2, 1, 3, 24) },
      .eps = (USBDescEndpoint[]) {
        { .bEndpointAddress = 0x01, .bmAttributes = 5, .wMaxPacketSize = 600, .bInterval = 4, .extra = (uint8_t[]) { 8, 0x25, 1, 0, 0, 0, 0, 0 } },
        { .bEndpointAddress = 0x81, .bmAttributes = 0x11, .wMaxPacketSize = 4, .bInterval = 4 } } },
    { .bInterfaceNumber = 2, .bAlternateSetting = 0, .bNumEndpoints = 0, .bInterfaceClass = 1, .bInterfaceSubClass = 2, .bInterfaceProtocol = 0x20 },
    { .bInterfaceNumber = 2, .bAlternateSetting = 1, .bNumEndpoints = 1, .bInterfaceClass = 1, .bInterfaceSubClass = 2, .bInterfaceProtocol = 0x20,
      .ndesc = 2, .descs = (USBDescOther[]) {
        D(16, 0x24, 1, 7, 0, 1, W32(1), 1, W32(0), 0),
        D(6, 0x24, 2, 1, 2, 16) },
      .eps = (USBDescEndpoint[]) { { .bEndpointAddress = 0x82, .bmAttributes = 5, .wMaxPacketSize = 200, .bInterval = 4, .extra = (uint8_t[]) { 8, 0x25, 1, 0, 0, 0, 0, 0 } } } },
    { .bInterfaceNumber = 3, .bNumEndpoints = 1, .bInterfaceClass = 3,
      .ndesc = 1, .descs = (USBDescOther[]) { D(9, 0x21, W16(0x0111), 0, 1, 0x22, W16(sizeof(report))) },
      .eps = (USBDescEndpoint[]) { { .bEndpointAddress = 0x83, .bmAttributes = 3, .wMaxPacketSize = 1, .bInterval = 8 } } },
};

static const USBDescDevice device = {
    .bcdUSB = 0x0200, .bDeviceClass = 0xef, .bDeviceSubClass = 2, .bDeviceProtocol = 1, .bMaxPacketSize0 = 64, .bNumConfigurations = 1,
    .confs = (USBDescConfig[]) { { .bNumInterfaces = 4, .bConfigurationValue = 1, .bmAttributes = USB_CFG_ATT_ONE, .bMaxPower = 50, .nif = ARRAY_SIZE(ifaces), .ifs = ifaces } },
};
static const USBDesc desc = { .id = { .idVendor = 0x46f4, .idProduct = 0x0ca4, .bcdDevice = 1, .iManufacturer = S_MAN, .iProduct = S_PROD, .iSerialNumber = S_SER }, .full = &device, .high = &device, .str = strings };

static void testaudio_control(USBDevice *dev, USBPacket *p, int request, int value, int index, int length, uint8_t *data)
{
    TestAudio *s = TESTAUDIO(dev);
    if (request == (InterfaceRequest | USB_REQ_GET_DESCRIPTOR) && value == 0x2200 && index == 3) { memcpy(data, report, sizeof(report)); p->actual_length = MIN(length, (int)sizeof(report)); return; }
    if (usb_desc_handle_control(dev, p, request, value, index, length, data) >= 0) return;
    int type = request >> 8, req = request & 255, cs = value >> 8, unit = index >> 8, iface = index & 255;
    if (iface == 3 && type == 0x21) return;                                  /* SET_IDLE */
    if (iface != 0) { p->status = USB_RET_STALL; return; }
    if (unit == 1 && cs == 1 && type == 0xa1 && req == 1) { stl_le_p(data, s->rate); p->actual_length = 4; return; }
    if (unit == 1 && cs == 2 && type == 0xa1 && req == 1) { data[0] = 1; p->actual_length = 1; return; }
    if (unit == 1 && cs == 1 && type == 0xa1 && req == 2) {
        uint8_t b[2 + 36]; static const uint32_t r[] = { 44100, 48000, 96000 };
        stw_le_p(b, 3); for (int i = 0; i < 3; i++) { stl_le_p(b + 2 + 12 * i, r[i]); stl_le_p(b + 6 + 12 * i, r[i]); stl_le_p(b + 10 + 12 * i, 0); }
        p->actual_length = MIN(length, (int)sizeof(b)); memcpy(data, b, p->actual_length); return;
    }
    if (unit == 1 && cs == 1 && type == 0x21 && req == 1) { s->rate = ldl_le_p(data); fprintf(stderr, "testaudio: rate %u\n", s->rate); return; }
    if ((unit == 3 || unit == 6) && (value & 255) == 0) {
        int k = unit == 6;
        if (cs == 1 && req == 1) { if (type == 0x21) { s->mute[k] = data[0]; fprintf(stderr, "testaudio: unit %d mute %d\n", unit, data[0]); } else { data[0] = s->mute[k]; p->actual_length = 1; } return; }
        if (cs == 2 && req == 1) { if (type == 0x21) { s->vol[k] = lduw_le_p(data); fprintf(stderr, "testaudio: unit %d volume %d\n", unit, s->vol[k]); } else { stw_le_p(data, s->vol[k]); p->actual_length = 2; } return; }
        if (cs == 2 && req == 2 && type == 0xa1) { uint8_t b[8]; stw_le_p(b, 1); stw_le_p(b + 2, -60 * 256); stw_le_p(b + 4, k ? 20 * 256 : 6 * 256); stw_le_p(b + 6, 256); p->actual_length = MIN(length, 8); memcpy(data, b, p->actual_length); return; }
    }
    p->status = USB_RET_STALL;
}

static double speed(TestAudio *s) { return s->rate * (1 + s->ppm / 1e6); }

static void testaudio_data(USBDevice *dev, USBPacket *p)
{
    TestAudio *s = TESTAUDIO(dev);
    if (p->pid == USB_TOKEN_OUT && p->ep->nr == 1 && s->alt[1]) {
        uint8_t b[1024]; size_t n = MIN(p->iov.size, sizeof(b));
        usb_packet_copy(p, b, n); s->packets++; s->frames += n / 6; if (n % 6) s->bad++;
        if (s->f) fwrite(b, 1, n, s->f);
        return;
    }
    if (p->pid == USB_TOKEN_IN && p->ep->nr == 1 && s->alt[1]) { uint8_t b[4]; stl_le_p(b, (uint32_t)(speed(s) / 8000 * 65536)); usb_packet_copy(p, b, 4); return; }
    if (p->pid == USB_TOKEN_IN && p->ep->nr == 2 && s->alt[2]) {
        uint8_t b[200]; s->rest += speed(s) / 1000; int n = MIN((int)s->rest, 100); s->rest -= n; static uint64_t t;
        for (int i = 0; i < n; i++) stw_le_p(b + 2 * i, (int16_t)(10000 * sin(2 * M_PI * 500 * t++ / s->rate)));
        usb_packet_copy(p, b, n * 2); return;
    }
    if (p->pid == USB_TOKEN_IN && p->ep->nr == 3) {
        uint8_t b = s->button & 3;
        if (b == s->sent) { p->status = USB_RET_NAK; return; }
        s->sent = b; usb_packet_copy(p, &b, 1); return;
    }
    p->status = USB_RET_STALL;
}

static void testaudio_set_interface(USBDevice *dev, int iface, int old, int value)
{
    TestAudio *s = TESTAUDIO(dev);
    if (iface != 1 && iface != 2) return;
    s->alt[iface] = value;
    fprintf(stderr, "testaudio: interface %d setting %d (%" PRIu64 " packets, %" PRIu64 " frames, %" PRIu64 " bad)\n", iface, value, s->packets, s->frames, s->bad);
    if (iface == 1 && s->f) fflush(s->f);
}
static void testaudio_reset(USBDevice *dev) { TestAudio *s = TESTAUDIO(dev); s->alt[1] = s->alt[2] = 0; s->sent = 0; }

static void testaudio_realize(USBDevice *dev, Error **errp)
{
    TestAudio *s = TESTAUDIO(dev);
    usb_desc_create_serial(dev); usb_desc_init(dev);
    s->rate = 44100; s->mute[0] = 1; s->vol[0] = s->vol[1] = -30 * 256; s->intr = usb_ep_get(dev, USB_TOKEN_IN, 3);
    if (s->out && !(s->f = fopen(s->out, "wb"))) error_setg(errp, "cannot write %s", s->out);
}
static void testaudio_unrealize(USBDevice *dev) { TestAudio *s = TESTAUDIO(dev); if (s->f) fclose(s->f); }

static void button_get(Object *o, Visitor *v, const char *n, void *opaque, Error **errp) { visit_type_uint32(v, n, &TESTAUDIO(o)->button, errp); }
static void button_set(Object *o, Visitor *v, const char *n, void *opaque, Error **errp) { TestAudio *s = TESTAUDIO(o); visit_type_uint32(v, n, &s->button, errp); if (s->intr) usb_wakeup(s->intr, 0); }

static const VMStateDescription vmstate_testaudio = { .name = TYPE_TESTAUDIO, .unmigratable = 1 };
static const Property testaudio_props[] = { DEFINE_PROP_STRING("out", TestAudio, out), DEFINE_PROP_INT32("ppm", TestAudio, ppm, 0) };

static void testaudio_class_init(ObjectClass *klass, const void *data)
{
    DeviceClass *dc = DEVICE_CLASS(klass); USBDeviceClass *uc = USB_DEVICE_CLASS(klass);
    uc->product_desc = "Test Headset"; uc->usb_desc = &desc; uc->realize = testaudio_realize; uc->unrealize = testaudio_unrealize;
    uc->handle_reset = testaudio_reset; uc->handle_control = testaudio_control; uc->handle_data = testaudio_data; uc->set_interface = testaudio_set_interface;
    dc->vmsd = &vmstate_testaudio; device_class_set_props(dc, testaudio_props); set_bit(DEVICE_CATEGORY_USB, dc->categories);
    object_class_property_add(klass, "button", "uint32", button_get, button_set, NULL, NULL);
}
static const TypeInfo testaudio_info = { .name = TYPE_TESTAUDIO, .parent = TYPE_USB_DEVICE, .instance_size = sizeof(TestAudio), .class_init = testaudio_class_init };
static void testaudio_register(void) { type_register_static(&testaudio_info); }
type_init(testaudio_register)
