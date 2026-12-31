/* Files as block devices: /dev/loop-control, LOOP_SET_FD, LOOP_CONFIGURE,
 * offsets, partitions, a file system on one, autoclear. "loop: N wrong" at the
 * end. Runs on Linux too (as root), without the part that makes the ext4. */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <linux/loop.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mount.h>
#include <sys/stat.h>
#include <sys/sysmacros.h>
#include <unistd.h>

static int wrong;
#define IS(what, got, want) do { errno = 0; long g_ = (long)(got); int e_ = errno; long w_ = (long)(want); \
    if (g_ == -1 && w_ < 0) g_ = -e_; if (g_ != w_) { wrong++; printf("WRONG %s: %ld (errno %d), expected %ld\n", what, g_, e_, w_); } else printf("ok    %s\n", what); } while (0)

static uint64_t bytes(int fd) { uint64_t n = 1; if (ioctl(fd, 0x80081272, &n)) return -1; return n; }
static int text(const char *p, char *o, int n) { int f = open(p, O_RDONLY); if (f < 0) { o[0] = 0; return -1; } int r = read(f, o, n - 1); close(f); if (r < 0) r = 0; o[r] = 0; if (r && o[r - 1] == '\n') o[r - 1] = 0; return r; }
static void node(char *p, int n) { sprintf(p, "/dev/loop%d", n); struct stat s; if (stat(p, &s)) mknod(p, S_IFBLK | 0660, makedev(7, n)); }

int main(void) {
    const char *img = "/tmp/loop.img";
    char p[64], q[128], t[256], buf[8192], back[8192];
    unlink(img);
    int f = open(img, O_RDWR | O_CREAT | O_TRUNC, 0600);
    IS("the file", ftruncate(f, 96 << 20), 0);
    int c = open("/dev/loop-control", O_RDWR);
    IS("control", c >= 0, 1);
    int n = ioctl(c, LOOP_CTL_GET_FREE);
    IS("a free one", n >= 0, 1);
    node(p, n);
    struct stat st;
    IS("its number", stat(p, &st) == 0 && S_ISBLK(st.st_mode) && major(st.st_rdev) == 7 && minor(st.st_rdev) == (unsigned)n, 1);
    int d = open(p, O_RDWR);
    IS("open while empty", d >= 0, 1);
    struct loop_info64 i;
    IS("status while empty", ioctl(d, LOOP_GET_STATUS64, &i), -ENXIO);
    IS("clear while empty", ioctl(d, LOOP_CLR_FD, 0), -ENXIO);
    IS("size while empty", bytes(d), 0);
    IS("a bad file", ioctl(d, LOOP_SET_FD, 999), -EBADF);
    IS("on itself", ioctl(d, LOOP_SET_FD, d), -EBADF);
    IS("set", ioctl(d, LOOP_SET_FD, f), 0);
    IS("set again", ioctl(d, LOOP_SET_FD, f), -EBUSY);
    IS("size", bytes(d), 96 << 20);
    /* data goes both ways */
    for (int k = 0; k < 8192; k++) buf[k] = k * 7 + (k >> 8);
    IS("write", pwrite(d, buf, 8192, 1000000 / 512 * 512), 8192);
    IS("sync", fsync(d), 0);
    memset(back, 0, 8192);
    IS("read from the file", pread(f, back, 8192, 1000000 / 512 * 512) == 8192 && !memcmp(buf, back, 8192), 1);
    IS("write to the file", pwrite(f, "hello", 5, 4096), 5);
    IS("read here", pread(d, back, 5, 4096) == 5 && !memcmp(back, "hello", 5), 1);
    IS("read at the end", pread(d, back, 8192, (96 << 20) - 512), 512);
    IS("read behind it", pread(d, back, 512, 96 << 20), 0);
    IS("write behind it", pwrite(d, buf, 512, 96 << 20), -ENOSPC);
    /* what is said about it */
    memset(&i, 0, sizeof i);
    i.lo_offset = 1 << 20; i.lo_sizelimit = 4 << 20; strcpy((char *)i.lo_file_name, img);
    IS("set status", ioctl(d, LOOP_SET_STATUS64, &i), 0);
    IS("size with a limit", bytes(d), 4 << 20);
    memset(&i, 0xff, sizeof i);
    IS("get status", ioctl(d, LOOP_GET_STATUS64, &i), 0);
    fstat(f, &st);
    IS("what it says", i.lo_offset == 1 << 20 && i.lo_sizelimit == 4 << 20 && i.lo_number == (unsigned)n && !strcmp((char *)i.lo_file_name, img) && i.lo_inode == st.st_ino, 1);
    struct loop_info o;
    IS("get the old status", ioctl(d, LOOP_GET_STATUS, &o) == 0 && o.lo_number == n && o.lo_offset == 1 << 20 && !strcmp(o.lo_name, img), 1);
    IS("an encryption", (i.lo_encrypt_type = 2, ioctl(d, LOOP_SET_STATUS64, &i)), -EINVAL);
    IS("bad block size", ioctl(d, LOOP_SET_BLOCK_SIZE, 1000), -EINVAL);
    IS("block size", ioctl(d, LOOP_SET_BLOCK_SIZE, 4096), 0);
    int ss = 0; ioctl(d, 0x1268, &ss);
    IS("is it", ss, 4096);
    IS("and back", ioctl(d, LOOP_SET_BLOCK_SIZE, 512), 0);
    sprintf(q, "/sys/block/loop%d/loop/backing_file", n); text(q, t, sizeof t);
    IS("in /sys", strcmp(t, img), 0);
    sprintf(q, "/sys/block/loop%d/loop/offset", n); text(q, t, sizeof t);
    IS("offset in /sys", atoi(t), 1 << 20);
    IS("remove one in use", ioctl(c, LOOP_CTL_REMOVE, n), -EBUSY);
    IS("clear", ioctl(d, LOOP_CLR_FD, 0), 0);
    IS("size after", bytes(d), 0);
    IS("read after", pread(d, back, 512, 0) <= 0, 1);
    sprintf(q, "/sys/block/loop%d/loop/backing_file", n);
    IS("gone from /sys", access(q, F_OK), -ENOENT);
    /* partitions */
    memset(buf, 0, 512);
    buf[446 + 4] = 0x83; *(uint32_t *)(buf + 454) = 2048; *(uint32_t *)(buf + 458) = 131072;
    buf[462 + 4] = 0x83; *(uint32_t *)(buf + 470) = 163840; *(uint32_t *)(buf + 474) = 8192;
    buf[510] = 0x55; buf[511] = 0xAA;
    IS("a table", pwrite(f, buf, 512, 0), 512);
    struct loop_config g = { .fd = f, .info.lo_flags = LO_FLAGS_PARTSCAN };
    IS("configure", ioctl(d, LOOP_CONFIGURE, &g), 0);
    for (int k = 0; k < 50 && (sprintf(q, "%sp2", p), access(q, F_OK)); k++) usleep(20000);
    int e = open(q, O_RDWR);
    IS("the second partition", e >= 0 && bytes(e) == 8192 * 512, 1);
    IS("write there", pwrite(e, "second", 6, 0), 6);
    fsync(e);
    IS("it is in the file", pread(f, back, 6, 163840 * 512) == 6 && !memcmp(back, "second", 6), 1);
    close(e);
    /* a file system on the first one */
    sprintf(q, "%sp1", p);
    e = open(q, O_RDWR);
    if (ioctl(e, 0x40104601, "looped\0\0\0\0\0\0\0\0\0\0") == 0) {
        close(e);
        mkdir("/tmp/lm", 0755);
        IS("mount", mount(q, "/tmp/lm", "ext4", 0, ""), 0);
        int w = open("/tmp/lm/big", O_RDWR | O_CREAT, 0644);
        int bad = 0;
        for (int k = 0; k < 512; k++) { memset(buf, k, 8192); if (write(w, buf, 8192) != 8192) bad++; }
        IS("4 MB to a file", bad, 0);
        close(w);
        IS("clear while mounted", ioctl(d, LOOP_CLR_FD, 0), 0);
        IS("still there", access("/tmp/lm/big", R_OK), 0);
        close(d);
        IS("umount", umount("/tmp/lm"), 0);
        d = open(p, O_RDWR);
        IS("let go by itself", ioctl(d, LOOP_GET_STATUS64, &i), -ENXIO);
        /* the first partition through an offset, read only */
        int r = open(img, O_RDONLY);
        struct loop_config h = { .fd = r, .info.lo_offset = 2048 * 512, .info.lo_sizelimit = 131072 * 512, .info.lo_flags = LO_FLAGS_AUTOCLEAR };
        IS("configure read only", ioctl(d, LOOP_CONFIGURE, &h), 0);
        IS("a write to it", pwrite(d, buf, 512, 0) < 0, 1);
        IS("mount to write", mount(p, "/tmp/lm", "ext4", 0, "") < 0, 1);
        IS("mount to read", mount(p, "/tmp/lm", "ext4", MS_RDONLY, ""), 0);
        w = open("/tmp/lm/big", O_RDONLY);
        for (int k = 0; k < 512; k++) { memset(buf, k, 8192); if (read(w, back, 8192) != 8192 || memcmp(buf, back, 8192)) bad++; }
        IS("the 4 MB", bad, 0);
        close(w); close(d);
        IS("umount again", umount("/tmp/lm"), 0);
        d = open(p, O_RDWR);
        IS("autoclear", ioctl(d, LOOP_GET_STATUS64, &i), -ENXIO);
    } else { printf("(no ext4 here: %d)\n", errno); close(e); ioctl(d, LOOP_CLR_FD, 0); }
    close(d);
    IS("add 77", ioctl(c, LOOP_CTL_ADD, 77), 77);
    IS("add it again", ioctl(c, LOOP_CTL_ADD, 77), -EEXIST);
    IS("its node", access("/dev/loop77", F_OK), 0);
    IS("remove it", ioctl(c, LOOP_CTL_REMOVE, 77) >= 0, 1);
    IS("remove it again", ioctl(c, LOOP_CTL_REMOVE, 77), -ENODEV);
    unlink(img);
    printf("loop: %d wrong\n", wrong);
    return wrong != 0;
}
