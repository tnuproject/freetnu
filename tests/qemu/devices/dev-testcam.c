/* usb-testcam: a USB Video Class 1.1 camera for tests, high speed, isochronous.
 *
 * Not part of QEMU. To build one with it (docs/testing.md): copy the file to
 * hw/usb/, add it to hw/usb/meson.build beside dev-wacom.c, build.
 *
 * Interface 1 sends YUY2 (640x480, 320x240) and, with jpeg=FILE, MJPEG 640x480
 * (every frame is that file). The picture: 8 vertical bars whose luma is
 * 16 + 28 * bar, chroma 128, and in the top left 16x16 pixels luma = frame
 * number, so that a test can tell torn, repeated and missing pictures.
 * Brightness is a control (0..255, default 128) added to nothing: it is kept.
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

#define TYPE_TESTCAM "usb-testcam"
OBJECT_DECLARE_SIMPLE_TYPE(TestCam, TESTCAM)

struct TestCam {
    USBDevice dev;
    char *jpeg;
    uint8_t *file; gsize file_len;
    uint8_t probe[34], commit[34];
    int alt;
    uint8_t bright;
    uint8_t *frame; size_t len, pos; int64_t due; uint32_t n; uint8_t fid;
};

#define W16(v) (v) & 255, (v) >> 8 & 255
#define W32(v) W16((v) & 0xffff), W16((uint32_t)(v) >> 16)
#define FRAME(sub, idx, w, h, size) { .data = (uint8_t[]) { 34, 0x24, sub, idx, 0, W16(w), W16(h), W32((size) * 40u), W32((size) * 240u), W32(size), W32(333333), 2, W32(333333), W32(1000000) } }

enum { S_MAN = 1, S_PROD, S_SER };
static const USBDescStrings strings = { [S_MAN] = "FreeTNU", [S_PROD] = "Test Camera", [S_SER] = "1" };

static const USBDescIface ifaces[] = {
    { .bInterfaceNumber = 0, .bNumEndpoints = 0, .bInterfaceClass = 0x0e, .bInterfaceSubClass = 1, .iInterface = S_PROD,
      .ndesc = 4, .descs = (USBDescOther[]) {
        { .data = (uint8_t[]) { 13, 0x24, 1, W16(0x0110), W16(13 + 18 + 12 + 9), W32(48000000), 1, 1 } },
        { .data = (uint8_t[]) { 18, 0x24, 2, 1, W16(0x0201), 0, 0, W16(0), W16(0), W16(0), 3, 0, 0, 0 } },
        { .data = (uint8_t[]) { 12, 0x24, 5, 2, 1, W16(0), 3, 1, 0, 0, 0 } },
        { .data = (uint8_t[]) { 9, 0x24, 3, 3, W16(0x0101), 0, 2, 0 } } } },
    { .bInterfaceNumber = 1, .bAlternateSetting = 0, .bNumEndpoints = 0, .bInterfaceClass = 0x0e, .bInterfaceSubClass = 2,
      .ndesc = 6, .descs = (USBDescOther[]) {
        { .data = (uint8_t[]) { 15, 0x24, 1, 2, W16(15 + 27 + 34 * 2 + 11 + 34), 0x81, 0, 3, 0, 0, 0, 1, 0, 0 } },
        { .data = (uint8_t[]) { 27, 0x24, 4, 1, 2, 'Y','U','Y','2',0,0,0x10,0,0x80,0,0,0xaa,0,0x38,0x9b,0x71, 16, 1, 0, 0, 0, 0 } },
        FRAME(5, 1, 640, 480, 614400), FRAME(5, 2, 320, 240, 153600),
        { .data = (uint8_t[]) { 11, 0x24, 6, 2, 1, 0, 1, 0, 0, 0, 0 } },
        FRAME(7, 1, 640, 480, 614400) } },
    { .bInterfaceNumber = 1, .bAlternateSetting = 1, .bNumEndpoints = 1, .bInterfaceClass = 0x0e, .bInterfaceSubClass = 2,
      .eps = (USBDescEndpoint[]) { { .bEndpointAddress = 0x81, .bmAttributes = 5, .wMaxPacketSize = 512, .bInterval = 1 } } },
    { .bInterfaceNumber = 1, .bAlternateSetting = 2, .bNumEndpoints = 1, .bInterfaceClass = 0x0e, .bInterfaceSubClass = 2,
      .eps = (USBDescEndpoint[]) { { .bEndpointAddress = 0x81, .bmAttributes = 5, .wMaxPacketSize = 1024, .bInterval = 1 } } },
    { .bInterfaceNumber = 1, .bAlternateSetting = 3, .bNumEndpoints = 1, .bInterfaceClass = 0x0e, .bInterfaceSubClass = 2,
      .eps = (USBDescEndpoint[]) { { .bEndpointAddress = 0x81, .bmAttributes = 5, .wMaxPacketSize = 1024 | 2 << 11, .bInterval = 1 } } },
};

static const USBDescDevice device = {
    .bcdUSB = 0x0200, .bDeviceClass = 0xef, .bDeviceSubClass = 2, .bDeviceProtocol = 1, .bMaxPacketSize0 = 64, .bNumConfigurations = 1,
    .confs = (USBDescConfig[]) { { .bNumInterfaces = 2, .bConfigurationValue = 1, .bmAttributes = USB_CFG_ATT_ONE, .bMaxPower = 50, .nif = ARRAY_SIZE(ifaces), .ifs = ifaces } },
};
static const USBDesc desc = { .id = { .idVendor = 0x46f4, .idProduct = 0x0ca3, .bcdDevice = 1, .iManufacturer = S_MAN, .iProduct = S_PROD, .iSerialNumber = S_SER }, .full = &device, .high = &device, .str = strings };

static void picture(TestCam *s)
{
    bool mjpeg = s->commit[2] == 2 && s->file; int w = s->commit[3] == 2 && !mjpeg ? 320 : 640, h = w * 3 / 4;
    s->n++; s->pos = 0; s->fid ^= 1;
    if (mjpeg) { s->len = s->file_len; memcpy(s->frame, s->file, s->len); return; }
    s->len = w * h * 2;
    for (int y = 0; y < h; y++)
        for (int x = 0; x < w; x++) { uint8_t *p = s->frame + (y * w + x) * 2; p[0] = x < 16 && y < 16 ? s->n : 16 + 28 * (x * 8 / w); p[1] = 128; }
}

static void testcam_control(USBDevice *dev, USBPacket *p, int request, int value, int index, int length, uint8_t *data)
{
    TestCam *s = TESTCAM(dev);
    if (usb_desc_handle_control(dev, p, request, value, index, length, data) >= 0) return;
    int req = request & 255, cs = value >> 8, unit = index >> 8, iface = index & 255;
    if (iface == 1 && (cs == 1 || cs == 2) && length <= 34) {
        uint8_t *c = cs == 1 ? s->probe : s->commit;
        if (req == 1) {
            memcpy(c, data, length);
            if (c[2] < 1 || c[2] > (s->file ? 2 : 1)) c[2] = 1;
            if (c[3] < 1 || c[3] > (c[2] == 2 ? 1 : 2)) c[3] = 1;
            uint32_t iv = ldl_le_p(c + 4); stl_le_p(c + 4, iv > 666666 ? 1000000 : 333333);
            uint32_t size = c[2] == 1 && c[3] == 2 ? 153600 : 614400;
            stl_le_p(c + 18, size); stl_le_p(c + 22, size == 153600 ? 1024 : 3072); stl_le_p(c + 26, 48000000);
            if (cs == 2) { s->pos = s->len = 0; s->due = 0; }
            return;
        }
        if (req >= 0x81 && req <= 0x84) { memcpy(data, c, length); p->actual_length = length; return; }
        if (req == 0x87) { memcpy(data, c, length); p->actual_length = length; return; }
    }
    if (iface == 0 && unit == 2 && cs == 2) {             /* brightness */
        int v = req == 0x81 ? s->bright : req == 0x82 ? 0 : req == 0x83 ? 255 : req == 0x84 ? 1 : 128;
        if (req == 1) { s->bright = data[0]; return; }
        if (req == 0x86) { data[0] = 3; p->actual_length = 1; return; }
        data[0] = v; data[1] = 0; p->actual_length = MIN(length, 2); return;
    }
    p->status = USB_RET_STALL;
}

static void testcam_data(USBDevice *dev, USBPacket *p)
{
    TestCam *s = TESTCAM(dev);
    static const int max[] = { 0, 512, 1024, 3072 };
    int64_t now = qemu_clock_get_ns(QEMU_CLOCK_VIRTUAL);
    if (p->pid != USB_TOKEN_IN || p->ep->nr != 1 || !s->alt) { p->status = USB_RET_STALL; return; }
    if (s->pos >= s->len) {
        if (now < s->due) { uint8_t h[2] = { 2, 0x80 | s->fid }; usb_packet_copy(p, h, 2); return; }
        if (!s->due || now - s->due > 1000000000) s->due = now;
        s->due += (int64_t)ldl_le_p(s->commit + 4) * 100; picture(s);
    }
    size_t room = MIN((size_t)max[s->alt], p->iov.size) - 12, n = MIN(room, s->len - s->pos);
    uint8_t h[12] = { 12, 0x80 | s->fid | (s->pos + n == s->len ? 2 : 0) };
    usb_packet_copy(p, h, 12); usb_packet_copy(p, s->frame + s->pos, n); s->pos += n;
}

static void testcam_set_interface(USBDevice *dev, int iface, int old, int value) { TestCam *s = TESTCAM(dev); if (iface == 1) { s->alt = value; s->pos = s->len = 0; s->due = 0; } }
static void testcam_reset(USBDevice *dev) { TestCam *s = TESTCAM(dev); s->alt = 0; s->pos = s->len = 0; }

static void testcam_realize(USBDevice *dev, Error **errp)
{
    TestCam *s = TESTCAM(dev); GError *e = NULL;
    usb_desc_create_serial(dev); usb_desc_init(dev);
    if (s->jpeg && !g_file_get_contents(s->jpeg, (char **)&s->file, &s->file_len, &e)) { error_setg(errp, "%s", e->message); return; }
    if (s->file_len > 614400) { error_setg(errp, "the JPEG file is too large"); return; }
    s->frame = g_malloc0(614400); s->bright = 128;
}
static void testcam_unrealize(USBDevice *dev) { TestCam *s = TESTCAM(dev); g_free(s->frame); g_free(s->file); }

static const VMStateDescription vmstate_testcam = { .name = TYPE_TESTCAM, .unmigratable = 1 };
static const Property testcam_props[] = { DEFINE_PROP_STRING("jpeg", TestCam, jpeg) };

static void testcam_class_init(ObjectClass *klass, const void *data)
{
    DeviceClass *dc = DEVICE_CLASS(klass); USBDeviceClass *uc = USB_DEVICE_CLASS(klass);
    uc->product_desc = "Test Camera"; uc->usb_desc = &desc; uc->realize = testcam_realize; uc->unrealize = testcam_unrealize;
    uc->handle_reset = testcam_reset; uc->handle_control = testcam_control; uc->handle_data = testcam_data; uc->set_interface = testcam_set_interface;
    dc->vmsd = &vmstate_testcam; device_class_set_props(dc, testcam_props); set_bit(DEVICE_CATEGORY_USB, dc->categories);
}
static const TypeInfo testcam_info = { .name = TYPE_TESTCAM, .parent = TYPE_USB_DEVICE, .instance_size = sizeof(TestCam), .class_init = testcam_class_init };
static void testcam_register(void) { type_register_static(&testcam_info); }
type_init(testcam_register)
