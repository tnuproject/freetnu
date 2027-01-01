/* peer.c: TIOCGPTPEER opens the slave of a pty without its name (Alacritty asks so); what the console does with escape sequences it does not know. */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/stat.h>
#include <unistd.h>
#ifndef TIOCGPTPEER
#define TIOCGPTPEER 0x5441
#endif
static int bad; static void is(const char *what, int ok) { printf("%s %s\n", ok ? "ok  " : "FAIL", what); bad += !ok; }
int main(int argc, char **argv) {
    if (argc > 1) { int c = open(argv[1], O_WRONLY | O_NOCTTY); static const char t[] = "\033[2J\033[H\033P+q544e\033\\A\033[>4;1mB\033]0;title\033\\C\033[?uD\033[=5uE\033[2 qF\033_Ga=q\033\\G \033[1;31mred\033[0m ABCDEFG red is all there is\n"; return write(c, t, sizeof t - 1) < 0; }
    int m = open("/dev/ptmx", O_RDWR | O_NOCTTY), no = 0; is("a master", m >= 0);
    is("locked: EIO", ioctl(m, TIOCGPTPEER, O_RDWR | O_NOCTTY) == -1 && errno == EIO);
    is("unlocked", ioctl(m, TIOCSPTLCK, &no) == 0);
    int s = ioctl(m, TIOCGPTPEER, O_RDWR | O_NOCTTY | O_CLOEXEC); is("the slave", s >= 0);
    is("close on exec", (fcntl(s, F_GETFD) & FD_CLOEXEC) != 0); is("a terminal", isatty(s));
    char n[64] = "", b[8] = ""; int e = ttyname_r(s, n, sizeof n); is("its name", e == 0 && !strncmp(n, "/dev/pts/", 9));
    if (e) { char l[64] = "", p[32]; snprintf(p, sizeof p, "/proc/self/fd/%d", s); ssize_t k = readlink(p, l, 63); struct stat a, b_; stat(l, &a); fstat(s, &b_); printf("     %d %zd %s, %llx:%llu %llx:%llu\n", e, k, l, (unsigned long long)a.st_dev, (unsigned long long)a.st_ino, (unsigned long long)b_.st_dev, (unsigned long long)b_.st_ino); int o = open(l, O_RDWR | O_NOCTTY); printf("     by its name: %d\n", ttyname_r(o, n, sizeof n)); close(o); }
    is("on a slave: EIO", ioctl(s, TIOCGPTPEER, O_RDWR) == -1 && errno == EIO);
    is("words go through", write(s, "hi", 2) == 2 && read(m, b, sizeof b) == 2 && !memcmp(b, "hi", 2));
    int t = ioctl(m, TIOCGPTPEER, O_RDWR | O_NOCTTY | O_NONBLOCK); is("does not wait", t >= 0 && read(t, b, 1) == -1 && errno == EAGAIN);
    close(t); close(s); is("nobody there any more", read(m, b, sizeof b) == -1 && errno == EIO);
    for (int i = 0; i < 300; i++) { int x = ioctl(m, TIOCGPTPEER, O_RDWR | O_NOCTTY); if (x < 0) { is("again and again", 0); break; } close(x); }
    printf("\n%s\n", bad ? "peer: FAILED" : "peer: all passed"); return bad != 0;
}
