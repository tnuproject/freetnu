/* Who is told what happens to files: inotify, F_NOTIFY, fanotify, leases,
 * O_ASYNC, and files found by handles. "notify: N wrong" at the end. Runs on
 * Linux too (as root, on ext4 or tmpfs). */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/fanotify.h>
#include <sys/inotify.h>
#include <sys/ioctl.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <sys/xattr.h>
#include <unistd.h>

static int wrong;
#define IS(what, got, want) do { errno = 0; long g_ = (long)(got); int e_ = errno; long w_ = (long)(want); \
    if (g_ == -1 && w_ < 0) g_ = -e_; if (g_ != w_) { wrong++; printf("WRONG %s: %ld (errno %d), expected %ld\n", what, g_, e_, w_); } else printf("ok    %s\n", what); } while (0)
#define D "/var/notify"

/* What inotify has to say, as "wd:mask:name" words. */
static char said[4096];
static const char *heard(int fd) {
    static char b[8192] __attribute__((aligned(8)));
    said[0] = 0;
    ssize_t n;
    while ((n = read(fd, b, sizeof b)) > 0)
        for (char *p = b; p < b + n; ) {
            struct inotify_event *e = (void *)p;
            snprintf(said + strlen(said), sizeof said - strlen(said), "%s%d:%x%s%s", said[0] ? " " : "", e->wd, e->mask, e->len ? ":" : "", e->len ? e->name : "");
            p += sizeof *e + e->len;
        }
    return said;
}
static void says(const char *what, int fd, const char *want) {
    const char *g = heard(fd);
    if (strcmp(g, want)) { wrong++; printf("WRONG %s: \"%s\", expected \"%s\"\n", what, g, want); } else printf("ok    %s\n", what);
}
static int make(const char *p, const char *text) { int f = open(p, O_CREAT | O_RDWR | O_TRUNC, 0644); if (text) write(f, text, strlen(text)); return f; }

static volatile int got, got_fd, got_code; static volatile long got_band;
static void on(int s, siginfo_t *i, void *c) { got = s; got_fd = i->si_fd; got_code = i->si_code; got_band = i->si_band; }
static void hear(int s) { struct sigaction a = { .sa_sigaction = on, .sa_flags = SA_SIGINFO | SA_RESTART }; sigaction(s, &a, 0); got = 0; }

static void watches(void) {
    int i = inotify_init1(IN_NONBLOCK | IN_CLOEXEC), f, w, v;
    char b[8];
    close(make(D "/a", "text"));
    w = inotify_add_watch(i, D "/a", IN_ALL_EVENTS);
    f = open(D "/a", O_RDWR); says("open", i, "1:20");
    read(f, b, 4); says("read", i, "1:1");
    write(f, "x", 1); says("write", i, "1:2");
    write(f, "x", 1); write(f, "x", 1); says("two writes are one event", i, "1:2");
    ftruncate(f, 1); says("ftruncate", i, "1:2");
    fchmod(f, 0600); says("fchmod", i, "1:4");
    close(f); says("close of one that writes", i, "1:8");
    f = open(D "/a", O_RDONLY); close(f); says("open and close", i, "1:20 1:10");
    chmod(D "/a", 0644); says("chmod", i, "1:4");
    truncate(D "/a", 0); says("truncate", i, "1:2");
    setxattr(D "/a", "user.x", "1", 1, 0); says("setxattr", i, "1:4");
    link(D "/a", D "/b"); says("link", i, "1:4");
    unlink(D "/b"); says("unlink of one name", i, "1:4");
    rename(D "/a", D "/c"); says("rename", i, "1:800");
    f = open(D "/c", O_RDONLY); heard(i);
    unlink(D "/c"); says("unlink while open", i, "1:4");
    close(f); says("the last close", i, "1:10 1:400 1:8000");
    IS("the watch is gone", inotify_rm_watch(i, w), -EINVAL);
    w = inotify_add_watch(i, D, IN_ALL_EVENTS);
    f = make(D "/f", "1"); close(f); says("in a directory", i, "2:100:f 2:20:f 2:2:f 2:8:f");
    mkdir(D "/d", 0755); says("mkdir", i, "2:40000100:d");
    rename(D "/f", D "/g"); says("rename in it", i, "2:40:f 2:80:g");
    link(D "/g", D "/h"); says("link in it", i, "2:100:h");
    unlink(D "/h"); says("unlink in it", i, "2:200:h");
    chmod(D "/g", 0600); says("chmod in it", i, "2:4:g");
    rmdir(D "/d"); says("rmdir in it", i, "2:40000200:d");
    chmod(D, 0700); says("chmod of itself", i, "2:40000004");
    IS("the same wd again", inotify_add_watch(i, D, IN_CREATE), w);
    IS("IN_MASK_CREATE", inotify_add_watch(i, D, IN_CREATE | IN_MASK_CREATE), -EEXIST);
    IS("no events", inotify_add_watch(i, D, 0), -EINVAL);
    close(open(D "/g", O_RDONLY)); says("only what was asked for", i, "");
    IS("one watch taken away", inotify_rm_watch(i, w), 0); says("which is told", i, "2:8000");
    v = inotify_add_watch(i, D "/g", IN_OPEN | IN_ONESHOT);
    close(open(D "/g", O_RDONLY)); close(open(D "/g", O_RDONLY)); says("one shot", i, "3:20 3:8000");
    v = inotify_add_watch(i, D "/g", IN_MODIFY);
    struct pollfd p = { i, POLLIN };
    IS("nothing to read", poll(&p, 1, 0), 0);
    if (!fork()) { usleep(100000); int f = open(D "/g", O_WRONLY); write(f, "y", 1); _exit(0); }
    IS("a wait for somebody else's write", poll(&p, 1, 5000), 1); wait(0);
    says("and what it was", i, "4:2");
    (void)v; close(i);
}

static void directories(void) {
    int f = open(D, O_RDONLY), g;
    hear(SIGRTMIN + 1);
    IS("F_SETSIG", fcntl(f, F_SETSIG, SIGRTMIN + 1), 0);
    IS("F_GETSIG", fcntl(f, F_GETSIG), SIGRTMIN + 1);
    IS("F_NOTIFY", fcntl(f, F_NOTIFY, DN_CREATE), 0);
    close(make(D "/n", 0)); IS("a file was made", got, SIGRTMIN + 1); IS("in this directory", got_fd, f);
    got = 0; close(make(D "/n2", 0)); IS("told once only", got, 0);
    IS("F_NOTIFY for long", fcntl(f, F_NOTIFY, DN_DELETE | DN_MULTISHOT), 0);
    unlink(D "/n"); IS("deleted", got, SIGRTMIN + 1); got = 0; unlink(D "/n2"); IS("and the next", got, SIGRTMIN + 1);
    g = make(D "/n", 0);
    IS("F_NOTIFY on a file", fcntl(g, F_NOTIFY, DN_CREATE), -ENOTDIR);
    close(g); close(f); got = 0; unlink(D "/n"); IS("closed: no more", got, 0);
}

static void signals(void) {
    int s[2]; char c;
    socketpair(AF_UNIX, SOCK_STREAM, 0, s);
    hear(SIGIO);
    IS("no owner", fcntl(s[0], F_GETOWN), 0);
    IS("F_SETOWN", fcntl(s[0], F_SETOWN, getpid()), 0); IS("F_GETOWN", fcntl(s[0], F_GETOWN), getpid());
    IS("O_ASYNC", fcntl(s[0], F_SETFL, O_ASYNC), 0); IS("is a flag", fcntl(s[0], F_GETFL) & O_ASYNC, O_ASYNC);
    got = 0; write(s[1], "x", 1); usleep(20000); IS("SIGIO", got, SIGIO);
    read(s[0], &c, 1); fcntl(s[0], F_SETSIG, SIGRTMIN + 2); hear(SIGRTMIN + 2);
    write(s[1], "x", 1); usleep(20000); IS("another signal", got, SIGRTMIN + 2); IS("for this descriptor", got_fd, s[0]); IS("POLL_IN", got_code, POLL_IN);
    IS("off", fcntl(s[0], F_SETFL, 0), 0); got = 0; write(s[1], "x", 1); usleep(20000); IS("nothing any more", got, 0);
    struct { int type, pid; } o = { 2, getpgrp() }; IS("F_SETOWN_EX", fcntl(s[0], F_SETOWN_EX, &o), 0); IS("minus the group", fcntl(s[0], F_GETOWN) , -getpgrp());
    o.type = o.pid = 0; IS("F_GETOWN_EX", fcntl(s[0], F_GETOWN_EX, &o), 0); IS("its type", o.type, 2); IS("its number", o.pid, getpgrp());
    o.type = 9; IS("a type there is not", fcntl(s[0], F_SETOWN_EX, &o), -EINVAL);
    int v = 1; IS("FIOASYNC", ioctl(s[0], FIOASYNC, &v), 0); IS("is the same flag", fcntl(s[0], F_GETFL) & O_ASYNC, O_ASYNC);
    close(s[0]); close(s[1]);
}

static void leases(void) {
    int f = make(D "/l", "abc"); close(f);
    f = open(D "/l", O_RDONLY);
    IS("F_GETLEASE without", fcntl(f, F_GETLEASE), F_UNLCK);
    IS("F_SETLEASE to read", fcntl(f, F_SETLEASE, F_RDLCK), 0); IS("F_GETLEASE", fcntl(f, F_GETLEASE), F_RDLCK);
    hear(SIGIO);
    int g = open(D "/l", O_RDONLY); IS("another reads", got, 0); close(g);
    IS("one that writes does not wait", open(D "/l", O_WRONLY | O_NONBLOCK), -EWOULDBLOCK); IS("the owner is told", got, SIGIO);
    IS("what it is to become", fcntl(f, F_GETLEASE), F_UNLCK);
    int p = fork(); if (!p) { alarm(10); int g = open(D "/l", O_WRONLY); _exit(g >= 0 ? 7 : errno); }
    usleep(100000); int st = 0; IS("it waits", waitpid(p, &st, WNOHANG), 0);
    IS("the lease is given back", fcntl(f, F_SETLEASE, F_UNLCK), 0); waitpid(p, &st, 0); IS("and it goes on", WEXITSTATUS(st), 7);
    close(f);
    f = open(D "/l", O_RDWR); IS("to write", fcntl(f, F_SETLEASE, F_WRLCK), 0); IS("to read, with one that writes", fcntl(f, F_SETLEASE, F_RDLCK), -EAGAIN);
    IS("on a directory", fcntl(open(D, O_RDONLY), F_SETLEASE, F_RDLCK), -EINVAL); close(f);
    f = open(D "/l", O_RDWR | O_NONBLOCK); IS("closed: no lease", f >= 0, 1); close(f);
}

static void handles(void) {
    struct { struct file_handle h; char b[128]; } h = { .h.handle_bytes = 0 };
    int m, r = open("/", O_RDONLY), f;
    close(make(D "/x", "found"));
    IS("how large", name_to_handle_at(AT_FDCWD, D "/x", &h.h, &m, 0), -EOVERFLOW); IS("some bytes", h.h.handle_bytes >= 8, 1);
    IS("name_to_handle_at", name_to_handle_at(AT_FDCWD, D "/x", &h.h, &m, 0), 0);
    rename(D "/x", D "/y");
    f = open_by_handle_at(r, &h.h, O_RDONLY); char b[8] = ""; read(f, b, 5); IS("found, with another name", strcmp(b, "found"), 0); close(f);
    unlink(D "/y"); IS("no longer there", open_by_handle_at(r, &h.h, O_RDONLY), -ESTALE);
    h.h.handle_bytes = 0; IS("a handle of nothing", open_by_handle_at(r, &h.h, O_RDONLY), -EINVAL);
    close(r);
}

static int fan(int fd, struct fanotify_event_metadata *e) { static char b[4096] __attribute__((aligned(8))); ssize_t n = read(fd, b, sizeof b); if (n > 0) memcpy(e, b, sizeof *e); return n; }
static void fans(void) {
    struct fanotify_event_metadata e; struct stat a, b;
    int f = fanotify_init(FAN_CLASS_NOTIF | FAN_NONBLOCK, O_RDONLY), g;
    IS("fanotify_init", f >= 0, 1);
    close(make(D "/f1", "one"));
    IS("fanotify_mark", fanotify_mark(f, FAN_MARK_ADD, FAN_OPEN | FAN_CLOSE | FAN_MODIFY, AT_FDCWD, D "/f1"), 0);
    IS("nothing yet", fan(f, &e), -EAGAIN);
    g = open(D "/f1", O_RDWR); fan(f, &e); IS("opened", e.mask, FAN_OPEN); IS("by us", e.pid, getpid());
    fstat(g, &a); fstat(e.fd, &b); IS("this file", a.st_ino, b.st_ino); close(e.fd); IS("its own descriptor says nothing", fan(f, &e), -EAGAIN);
    write(g, "x", 1); close(g); fan(f, &e); IS("both in one", e.mask, FAN_MODIFY | FAN_CLOSE_WRITE); close(e.fd);
    IS("dirent events need handles", fanotify_mark(f, FAN_MARK_ADD, FAN_CREATE, AT_FDCWD, D), -EINVAL);
    IS("a mark there is not", fanotify_mark(f, FAN_MARK_REMOVE, FAN_OPEN, AT_FDCWD, D), -ENOENT);
    IS("the whole mount", fanotify_mark(f, FAN_MARK_ADD | FAN_MARK_MOUNT, FAN_OPEN_EXEC, AT_FDCWD, "/"), 0);
    if (!fork()) { execl("/bin/true", "true", (char *)0); _exit(1); } wait(0);
    fan(f, &e); IS("a program was started", e.mask, FAN_OPEN_EXEC); close(e.fd); close(f);
    f = fanotify_init(FAN_CLASS_CONTENT, O_RDONLY);
    IS("asked before", fanotify_mark(f, FAN_MARK_ADD, FAN_OPEN_PERM, AT_FDCWD, D "/f1"), 0);
    for (int yes = 1; yes >= 0; yes--) {
        int p = fork(); if (!p) { close(f); int g = open(D "/f1", O_RDONLY); _exit(g >= 0 ? 7 : errno); }
        fan(f, &e); IS("asks", e.mask, FAN_OPEN_PERM);
        struct fanotify_response r = { e.fd, yes ? FAN_ALLOW : FAN_DENY }; IS("the answer", write(f, &r, sizeof r), sizeof r); close(e.fd);
        int st; waitpid(p, &st, 0); IS(yes ? "allowed" : "refused", WEXITSTATUS(st), yes ? 7 : EPERM);
    }
    close(f);
    f = fanotify_init(FAN_CLASS_NOTIF | FAN_REPORT_DFID_NAME | FAN_NONBLOCK, 0);
    IS("with names", fanotify_mark(f, FAN_MARK_ADD | FAN_MARK_ONLYDIR, FAN_CREATE | FAN_DELETE | FAN_ONDIR, AT_FDCWD, D), 0);
    mkdir(D "/fd", 0755);
    static char w[4096] __attribute__((aligned(8))); ssize_t n = read(f, w, sizeof w);
    struct fanotify_event_metadata *q = (void *)w; struct fanotify_event_info_fid *i = (void *)(q + 1); struct file_handle *h = (void *)i->handle;
    IS("a directory was made", n > 0 ? q->mask : 0, FAN_CREATE | FAN_ONDIR); IS("no descriptor", q->fd == FAN_NOFD, 1); IS("a name with it", i->hdr.info_type, FAN_EVENT_INFO_TYPE_DFID_NAME);
    IS("which one", strcmp((char *)h->f_handle + h->handle_bytes, "fd"), 0);
    int d = open("/", O_RDONLY), o = open_by_handle_at(d, h, O_RDONLY); fstat(o, &a); stat(D, &b); IS("where", a.st_ino, b.st_ino);
    rmdir(D "/fd"); close(f); close(o); close(d);
}

int main(void) {
    setvbuf(stdout, 0, _IONBF, 0);
    system("rm -rf " D); mkdir(D, 0755);
    watches(); directories(); signals(); leases(); handles(); fans();
    system("rm -rf " D);
    printf("notify: %d wrong\n", wrong);
    return wrong != 0;
}
