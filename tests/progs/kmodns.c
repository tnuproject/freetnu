/* Root of a user namespace asks the kernel to load a driver image
 * (tests/qemu/kmod.txt): only the root of the system may. Run as root:
 *   kmodns NAME      exit status 0 when the kernel refused with EPERM */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <sched.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

static int put(const char *path, const char *text)
{
	int fd = open(path, O_WRONLY);
	if (fd < 0) return -1;
	int r = write(fd, text, strlen(text)) == (ssize_t)strlen(text) ? 0 : -1;
	close(fd);
	return r;
}

int main(int argc, char **argv)
{
	if (argc != 2) { fprintf(stderr, "usage: kmodns NAME\n"); return 2; }
	if (unshare(CLONE_NEWUSER)) { perror("kmodns: unshare"); return 2; }
	/* uid 0 in here is uid 0 outside: every file permission still passes */
	put("/proc/self/setgroups", "deny");
	if (put("/proc/self/uid_map", "0 0 1") || put("/proc/self/gid_map", "0 0 1")) { perror("kmodns: maps"); return 2; }
	int fd = open("/proc/sys/kernel/kmod_load", O_WRONLY);
	if (fd < 0) { printf("kmodns: open: %s\n", strerror(errno)); return errno == EPERM || errno == EACCES ? 0 : 1; }
	ssize_t r = write(fd, argv[1], strlen(argv[1]));
	if (r < 0) { printf("kmodns: uid %d in a user namespace: %s\n", (int)getuid(), strerror(errno)); return errno == EPERM ? 0 : 1; }
	printf("kmodns: THE KERNEL LOADED %s FOR A NAMESPACE'S ROOT\n", argv[1]);
	return 1;
}
