/* openat2's rules for the way to a file, and /proc/self/exe of a program
 * whose file was removed. */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <unistd.h>
static int bad, dir;
static void ok(const char *what, int good) { printf("%s %s\n", good ? "ok  " : "FAIL", what); bad |= !good; }
static int try(int at, const char *path, unsigned long flags, unsigned long mode, unsigned long how) {
    unsigned long h[3] = { flags, mode, how };
    int fd = syscall(437, at, path, h, sizeof h);
    if (fd < 0) return -errno;
    close(fd); return 0;
}
static void put(const char *path) { int fd = open(path, O_CREAT | O_WRONLY, 0644); write(fd, "x", 1); close(fd); }
int main(int argc, char **argv) {
    if (argc > 1) { char b[4]; int fd; unlink(argv[0]); fd = open("/proc/self/exe", O_RDONLY); return !(fd >= 0 && read(fd, b, 4) == 4 && !memcmp(b, "\177ELF", 4)); }
    char t[] = "/tmp/openat2.XXXXXX"; mkdtemp(t); chdir(t);
    mkdir("d", 0755); mkdir("d/e", 0755); put("out"); put("d/in"); put("d/e/deep");
    symlink("in", "d/near"); symlink("../out", "d/up"); symlink("/in", "d/abs"); symlink("/proc/self/cwd/out", "d/magic");
    dir = open("d", O_PATH | O_DIRECTORY);
    enum { XDEV = 1, NOMAGIC = 2, NOLINKS = 4, BENEATH = 8, INROOT = 16 };
    ok("plain", !try(dir, "up", O_RDONLY, 0, 0));
    ok("beneath: inside", !try(dir, "e/../near", O_RDONLY, 0, BENEATH));
    ok("beneath: ..", try(dir, "../out", O_RDONLY, 0, BENEATH) == -EXDEV);
    ok("beneath: link up", try(dir, "up", O_RDONLY, 0, BENEATH) == -EXDEV);
    ok("beneath: absolute link", try(dir, "abs", O_RDONLY, 0, BENEATH) == -EXDEV);
    ok("beneath: absolute path", try(dir, "/etc", O_RDONLY, 0, BENEATH) == -EXDEV);
    ok("in root: absolute link", !try(dir, "abs", O_RDONLY, 0, INROOT));
    ok("in root: absolute path", !try(dir, "/e/deep", O_RDONLY, 0, INROOT));
    ok("in root: .. stays", !try(dir, "../../in", O_RDONLY, 0, INROOT));
    ok("in root: link up", try(dir, "up", O_RDONLY, 0, INROOT) == -ENOENT);
    ok("in root: create", !try(dir, "/new", O_CREAT | O_WRONLY, 0600, INROOT) && !access("d/new", F_OK));
    ok("no links", try(dir, "near", O_RDONLY, 0, NOLINKS) == -ELOOP);
    ok("no magic links", try(dir, "/proc/self/cwd/out", O_RDONLY, 0, NOMAGIC) == -ELOOP);
    ok("ordinary links without magic", !try(dir, "near", O_RDONLY, 0, NOMAGIC));
    ok("one mount", !try(dir, "in", O_RDONLY, 0, XDEV));
    ok("mode without O_CREAT", try(dir, "in", O_RDONLY, 0600, 0) == -EINVAL);
    ok("unknown flags", try(dir, "in", O_RDONLY, 0, 1 << 20) == -EINVAL);
    char cmd[200]; int st;
    snprintf(cmd, sizeof cmd, "cp %s copy && chmod 755 copy", argv[0]); system(cmd);
    if (!fork()) { execl("./copy", "./copy", "x", (char *)0); _exit(9); }
    wait(&st); ok("/proc/self/exe of a removed program", st == 0);
    snprintf(cmd, sizeof cmd, "rm -r %s", t); chdir("/"); system(cmd);
    return bad;
}
