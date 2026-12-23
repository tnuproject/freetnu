/* Firmware loading as a driver in process context does it
 * (drivers::firmware::load, through /dev/gfxtest):
 *   fwload NAME      prints the size of /lib/firmware/NAME, or the error
 * Exit status 0 when the file was loaded. */
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <sys/ioctl.h>
#include <unistd.h>

#define GT_FIRMWARE 0x4704

int main(int argc, char **argv)
{
	if (argc != 2) { fprintf(stderr, "usage: fwload NAME\n"); return 2; }
	int dev = open("/dev/gfxtest", O_RDWR);
	if (dev < 0) { printf("fwload: /dev/gfxtest: %s (boot with gfxtest)\n", strerror(errno)); return 2; }
	long r = ioctl(dev, GT_FIRMWARE, argv[1]);
	if (r < 0) { printf("fwload: %s: %s\n", argv[1], strerror(errno)); return 1; }
	printf("fwload: %s: %ld bytes\n", argv[1], r);
	return 0;
}
