// doomgeneric platform layer for FreeTNU.
// Video: /dev/fb0 (Linux fbdev ABI, mmap'd), console switched to KD_GRAPHICS.
// Input: /dev/kbd delivers raw PC scancodes (set 1) from PS/2 and USB HID.
#include "doomkeys.h"
#include "doomgeneric.h"

#include <fcntl.h>
#include <linux/fb.h>
#include <linux/kd.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <termios.h>
#include <time.h>
#include <unistd.h>

static uint8_t *fb;
static int fb_fd = -1, kbd_fd = -1;
static unsigned fb_w, fb_h, fb_stride, fb_bpp, off_x, off_y, scale = 1;
static struct timespec t0;
static struct termios saved_tio;
static int have_tio;

#define QSIZE 64
static unsigned short keyq[QSIZE];
static unsigned qr, qw;
static int e0;

static unsigned char xlat(unsigned sc, int ext) {
    if (ext) switch (sc) {
        case 0x48: return KEY_UPARROW;   case 0x50: return KEY_DOWNARROW;
        case 0x4B: return KEY_LEFTARROW; case 0x4D: return KEY_RIGHTARROW;
        case 0x1D: return KEY_FIRE;      case 0x38: return KEY_LALT;
        case 0x1C: return KEY_ENTER;     case 0x47: return KEY_HOME;
        case 0x4F: return KEY_END;       case 0x49: return KEY_PGUP;
        case 0x51: return KEY_PGDN;      case 0x52: return KEY_INS;
        case 0x53: return KEY_DEL;       default: return 0;
    }
    static const char row1[] = "1234567890-=";
    static const char row2[] = "qwertyuiop[]";
    static const char row3[] = "asdfghjkl;'`";
    static const char row4[] = "\\zxcvbnm,./";
    switch (sc) {
        case 0x01: return KEY_ESCAPE;   case 0x0E: return KEY_BACKSPACE;
        case 0x0F: return KEY_TAB;      case 0x1C: return KEY_ENTER;
        case 0x1D: return KEY_FIRE;     case 0x2A: case 0x36: return KEY_RSHIFT;
        case 0x38: return KEY_LALT;     case 0x39: return KEY_USE;
        case 0x3A: return KEY_CAPSLOCK;
        case 0x3B: case 0x3C: case 0x3D: case 0x3E: case 0x3F:
        case 0x40: case 0x41: case 0x42: case 0x43: case 0x44: return 0x80 + sc;
        case 0x57: return KEY_F11;      case 0x58: return KEY_F12;
        case 0x48: return KEY_UPARROW;  case 0x50: return KEY_DOWNARROW;   // keypad arrows
        case 0x4B: return KEY_LEFTARROW; case 0x4D: return KEY_RIGHTARROW;
    }
    if (sc >= 0x02 && sc <= 0x0D) return row1[sc - 0x02];
    if (sc >= 0x10 && sc <= 0x1B) return row2[sc - 0x10];
    if (sc >= 0x1E && sc <= 0x29) return row3[sc - 0x1E];
    if (sc >= 0x2B && sc <= 0x35) return row4[sc - 0x2B];
    return 0;
}

static void restore(void) {
    int tty = open("/dev/tty", O_RDWR);
    if (tty >= 0) {
        ioctl(tty, KDSETMODE, KD_TEXT);
        if (have_tio) tcsetattr(tty, TCSAFLUSH, &saved_tio);
        close(tty);
    }
    if (kbd_fd >= 0) { close(kbd_fd); kbd_fd = -1; }
}

static void on_signal(int s) { restore(); signal(s, SIG_DFL); raise(s); }

void DG_Init(void) {
    struct fb_var_screeninfo v; struct fb_fix_screeninfo f;
    fb_fd = open("/dev/fb0", O_RDWR);
    if (fb_fd < 0) { perror("doom: /dev/fb0"); exit(1); }
    if (ioctl(fb_fd, FBIOGET_VSCREENINFO, &v) < 0 || ioctl(fb_fd, FBIOGET_FSCREENINFO, &f) < 0) { perror("doom: fb ioctl"); exit(1); }
    fb_w = v.xres; fb_h = v.yres; fb_stride = f.line_length; fb_bpp = v.bits_per_pixel / 8;
    if (fb_bpp != 4) { fprintf(stderr, "doom: need a 32 bpp framebuffer (have %u bpp)\n", v.bits_per_pixel); exit(1); }
    fb = mmap(NULL, (size_t)fb_stride * fb_h, PROT_READ | PROT_WRITE, MAP_SHARED, fb_fd, 0);
    if (fb == MAP_FAILED) { perror("doom: mmap fb"); exit(1); }
    while ((scale + 1) * DOOMGENERIC_RESX <= fb_w && (scale + 1) * DOOMGENERIC_RESY <= fb_h) scale++;
    off_x = (fb_w - DOOMGENERIC_RESX * scale) / 2;
    off_y = (fb_h - DOOMGENERIC_RESY * scale) / 2;
    memset(fb, 0, (size_t)fb_stride * fb_h);

    kbd_fd = open("/dev/kbd", O_RDONLY | O_NONBLOCK);
    if (kbd_fd < 0) { perror("doom: /dev/kbd"); exit(1); }
    int tty = open("/dev/tty", O_RDWR);
    if (tty >= 0) {
        if (tcgetattr(tty, &saved_tio) == 0) {
            struct termios raw = saved_tio; have_tio = 1;
            raw.c_lflag &= ~(ICANON | ECHO | ISIG);
            tcsetattr(tty, TCSANOW, &raw);
        }
        ioctl(tty, KDSETMODE, KD_GRAPHICS);
        close(tty);
    }
    atexit(restore);
    signal(SIGINT, on_signal); signal(SIGTERM, on_signal); signal(SIGSEGV, on_signal);
    clock_gettime(CLOCK_MONOTONIC, &t0);
}

void DG_DrawFrame(void) {
    uint8_t buf[256];
    ssize_t n;
    while ((n = read(kbd_fd, buf, sizeof buf)) > 0) {
        for (ssize_t i = 0; i < n; i++) {
            unsigned sc = buf[i];
            if (sc == 0xE0) { e0 = 1; continue; }
            unsigned char k = xlat(sc & 0x7F, e0);
            e0 = 0;
            if (!k) continue;
            keyq[qw % QSIZE] = (unsigned short)(((sc & 0x80) ? 0 : 1) << 8 | k);
            qw++;
            if (qw - qr > QSIZE) qr = qw - QSIZE;
        }
    }
    for (unsigned y = 0; y < DOOMGENERIC_RESY; y++) {
        uint32_t *src = DG_ScreenBuffer + y * DOOMGENERIC_RESX;
        for (unsigned sy = 0; sy < scale; sy++) {
            uint32_t *dst = (uint32_t *)(fb + (size_t)(off_y + y * scale + sy) * fb_stride) + off_x;
            if (scale == 1) { memcpy(dst, src, DOOMGENERIC_RESX * 4); continue; }
            for (unsigned x = 0; x < DOOMGENERIC_RESX; x++)
                for (unsigned sx = 0; sx < scale; sx++) *dst++ = src[x];
        }
    }
}

void DG_SleepMs(uint32_t ms) { struct timespec ts = { ms / 1000, (long)(ms % 1000) * 1000000L }; nanosleep(&ts, NULL); }

uint32_t DG_GetTicksMs(void) {
    struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t);
    return (uint32_t)((t.tv_sec - t0.tv_sec) * 1000 + (t.tv_nsec - t0.tv_nsec) / 1000000);
}

int DG_GetKey(int *pressed, unsigned char *key) {
    if (qr == qw) return 0;
    unsigned short v = keyq[qr % QSIZE]; qr++;
    *pressed = v >> 8; *key = v & 0xff;
    return 1;
}

void DG_SetWindowTitle(const char *title) { (void)title; }

int main(int argc, char **argv) {
    doomgeneric_Create(argc, argv);
    for (;;) doomgeneric_Tick();
    return 0;
}
