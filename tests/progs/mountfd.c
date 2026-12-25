// open_tree, move_mount, fsopen, fsconfig, fsmount, fspick, mount_setattr,
// file capabilities and overlays, as root and as the root of a user namespace.
#define _GNU_SOURCE
#include <grp.h>
#include <signal.h>
#include <errno.h>
#include <fcntl.h>
#include <sched.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mount.h>
#include <sys/stat.h>
#include <sys/statfs.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <sys/xattr.h>
#include <unistd.h>
static int bad;
#define T(name, c) do { if (c) printf("ok %s\n", name); else { printf("BAD %s (errno %d %s)\n", name, errno, strerror(errno)); bad++; } } while (0)
static long open_tree(int d, const char *p, unsigned f) { return syscall(428, d, p, f); }
static long move_mount_(int d, const char *p, int e, const char *q, unsigned f) { return syscall(429, d, p, e, q, f); }
static long fsopen_(const char *n, unsigned f) { return syscall(430, n, f); }
static long fsconfig_(int fd, unsigned c, const char *k, const void *v, int a) { return syscall(431, fd, c, k, v, a); }
static long fsmount_(int fd, unsigned f, unsigned a) { return syscall(432, fd, f, a); }
static long fspick_(int d, const char *p, unsigned f) { return syscall(433, d, p, f); }
struct attr { uint64_t set, clr, prop, userns; };
static long setattr_(int d, const char *p, unsigned f, uint64_t set, uint64_t clr) { struct attr a = { set, clr, 0, 0 }; return syscall(442, d, p, f, &a, sizeof a); }
static int put(const char *p, const char *s) { int fd = open(p, O_CREAT | O_WRONLY | O_TRUNC, 0644); if (fd < 0) return -1; int r = write(fd, s, strlen(s)) == (ssize_t)strlen(s) ? 0 : -1; close(fd); return r; }
static int is(const char *p, const char *s) { char b[64] = ""; int fd = open(p, O_RDONLY); if (fd < 0) return 0; int n = read(fd, b, 63); close(fd); return n == (int)strlen(s) && !memcmp(b, s, n); }
#define D "/tmp/mountfd"
#define RECURSIVE 0x8000

static void calls(const char *who, int own) {
	printf("-- %s\n", who);
	mkdir(D, 0755); T("tmpfs", !mount("t", D, "tmpfs", 0, "mode=755"));
	mkdir(D "/a", 0755); mkdir(D "/a/sub", 0755); mkdir(D "/b", 0755); mkdir(D "/c", 0755);
	put(D "/a/f", "one");
	T("mount below", !mount("t", D "/a/sub", "tmpfs", 0, 0) && !put(D "/a/sub/g", "two"));
	int t = open_tree(AT_FDCWD, D "/a", 1 | O_CLOEXEC | RECURSIVE);
	T("open_tree", t >= 0);
	int f = openat(t, "f", O_RDONLY); T("a file in the tree", f >= 0); close(f);
	f = openat(t, "sub/g", O_RDONLY); T("in the mount below", f >= 0); close(f);
	T("read-only", !setattr_(t, "", AT_EMPTY_PATH | RECURSIVE, 1, 0));
	T("move_mount", !move_mount_(t, "", AT_FDCWD, D "/b", 4));
	T("it is there", is(D "/b/f", "one") && is(D "/b/sub/g", "two"));
	errno = 0; T("read-only there", put(D "/b/f", "x") < 0 && errno == EROFS);
	// (the tree of the initial namespace has one mount there, whatever leads to it)
	errno = 0; if (own) T("and below", put(D "/b/sub/g", "x") < 0 && errno == EROFS);
	T("not at the origin", !put(D "/a/f", "new") && is(D "/b/f", "new"));
	errno = 0; T("moved once", move_mount_(t, "", AT_FDCWD, D "/c", 4) == 0 && is(D "/c/f", "new") && !is(D "/b/f", "new"));
	T("writable again", !setattr_(AT_FDCWD, D "/c", RECURSIVE, 0, 1) && !put(D "/c/f", "again"));
	close(t);
	T("umount", !umount2(D "/c", MNT_DETACH));
	t = open_tree(AT_FDCWD, D "/a", 0); struct stat s1, s2;
	T("without a copy", t >= 0 && !fstat(t, &s1) && !stat(D "/a", &s2) && s1.st_ino == s2.st_ino); close(t);
	int c = fsopen_("tmpfs", 1); T("fsopen", c >= 0);
	T("fsconfig", !fsconfig_(c, 1, "mode", "700", 0) && !fsconfig_(c, 1, "source", "mine", 0) && !fsconfig_(c, 6, 0, 0, 0));
	int m = fsmount_(c, 1, 2 | 8); T("fsmount", m >= 0);
	errno = 0; T("fsmount again", fsmount_(c, 1, 0) < 0 && errno == EINVAL);
	int g = openat(m, "x", O_CREAT | O_WRONLY, 0644); T("a file before it has a name", g >= 0); close(g);
	struct statfs sf; T("fstatfs", !fstatfs(m, &sf) && sf.f_type == 0x01021994);
	T("mounted", !move_mount_(m, "", AT_FDCWD, D "/b", 4) && !access(D "/b/x", F_OK) && !stat(D "/b", &s1) && (s1.st_mode & 0777) == 0700);
	close(m); close(c);
	c = fspick_(AT_FDCWD, D "/b", 1); T("fspick", c >= 0 && !fsconfig_(c, 0, "ro", 0, 0) && !fsconfig_(c, 7, 0, 0, 0)); close(c);
	errno = 0; T("reconfigured", open(D "/b/y", O_CREAT | O_WRONLY, 0644) < 0 && errno == EROFS);
	T("umount", !umount2(D "/b", 0));
	errno = 0; T("unknown filesystem", fsopen_("nothing", 0) < 0 && errno == ENODEV);
	// a tree nobody mounted goes with its descriptor
	t = open_tree(AT_FDCWD, D "/a", 1 | RECURSIVE); close(t);
	// overlay
	mkdir(D "/low", 0755); mkdir(D "/up", 0755); mkdir(D "/work", 0755); mkdir(D "/all", 0755); mkdir(D "/low/dir", 0755);
	put(D "/low/one", "1"); put(D "/low/two", "2"); put(D "/low/dir/three", "3");
	T("overlay", !mount("o", D "/all", "overlay", 0, "lowerdir=" D "/low,upperdir=" D "/up,workdir=" D "/work,userxattr"));
	T("overlay: read", is(D "/all/one", "1"));
	T("overlay: write", !put(D "/all/one", "changed") && is(D "/low/one", "1") && is(D "/up/one", "changed"));
	T("overlay: remove", !unlink(D "/all/two") && access(D "/all/two", F_OK) && is(D "/low/two", "2"));
	T("overlay: below", !put(D "/all/dir/four", "4") && is(D "/up/dir/four", "4") && is(D "/all/dir/three", "3"));
	T("overlay: umount", !umount(D "/all"));
	T("overlay: again", !mount("o", D "/all", "overlay", 0, "lowerdir=" D "/low,upperdir=" D "/up,workdir=" D "/work,userxattr") && access(D "/all/two", F_OK) && is(D "/all/one", "changed"));
	umount(D "/all");
	T("done", !umount2(D, MNT_DETACH));
}

static void user(void) {
	// overlays do not hand out what belongs to others
	mkdir("/tmp/mfd", 0777); chmod("/tmp/mfd", 0777); mkdir("/tmp/mfd/own", 0777); chmod("/tmp/mfd/own", 0777);
	mkdir("/tmp/mfd/low", 0777); chmod("/tmp/mfd/low", 0777); put("/tmp/mfd/low/roots", "x"); chmod("/tmp/mfd/low/roots", 0666);
	pid_t p = fork(); int st;
	if (!p) {
		bad = 0;
		if (setgid(1000) || setuid(1000)) exit(1);
		mkdir("/tmp/mfd/own/up", 0755); mkdir("/tmp/mfd/own/work", 0755); mkdir("/tmp/mfd/own/all", 0755);
		T("user namespace", !unshare(CLONE_NEWUSER | CLONE_NEWNS));
		put("/proc/self/setgroups", "deny"); T("maps", !put("/proc/self/uid_map", "0 1000 1") && !put("/proc/self/gid_map", "0 1000 1"));
		calls("root of a user namespace", 1);
		errno = 0; T("upper directory of root", mount("o", "/tmp/mfd/own/all", "overlay", 0, "lowerdir=/tmp/mfd/low,upperdir=/etc,workdir=/tmp/mfd/own/work,userxattr") < 0);
		T("file of root below", !mount("o", "/tmp/mfd/own/all", "overlay", 0, "lowerdir=/tmp/mfd/low,upperdir=/tmp/mfd/own/up,workdir=/tmp/mfd/own/work,userxattr"));
		errno = 0; T("is not copied", open("/tmp/mfd/own/all/roots", O_WRONLY) < 0 && errno == EOVERFLOW);
		umount("/tmp/mfd/own/all");
		// what the initial namespace had read-only stays so
		errno = 0; T("no capability of the file for others", setxattr("/tmp/mfd/low/roots", "security.capability", "\1\0\0\2\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0", 20, 0) < 0 && errno == EPERM);
		exit(bad);
	}
	waitpid(p, &st, 0); bad += WEXITSTATUS(st);
}

// what pasta does: a directory of /proc opened before the program shuts
// itself in must go on answering, in the names of the /proc it is from
static void later(int fd, const char *when) {
	char m[80]; struct stat st;
	int f = openat(fd, "net", O_PATH | O_CLOEXEC); snprintf(m, sizeof m, "ns/net %s", when); T(m, f >= 0);
	if (f >= 0) { snprintf(m, sizeof m, "it is a namespace, %s", when); struct statfs sf; T(m, !fstatfs(f, &sf) && sf.f_type == 0x6e736673); close(f); }
	snprintf(m, sizeof m, "fstatat %s", when); T(m, !fstatat(fd, "net", &st, 0));
}
// and who may not look at that process learns that it is there
static void notours(void) {
	printf("-- the namespaces and files of somebody else\n");
	pid_t a = fork(); if (!a) { for (;;) pause(); }
	char q[64]; snprintf(q, sizeof q, "/proc/%d/ns", a);
	int fd = open(q, O_RDONLY | O_DIRECTORY | O_CLOEXEC), st;
	pid_t p = fork();
	if (!p) {
		bad = 0; setgroups(0, 0); if (setgid(1000) || setuid(1000)) exit(9);
		for (int i = 0; i < 2; i++) {
			errno = 0; T("by the directory", openat(fd, "net", O_PATH) < 0 && errno == EACCES);
			snprintf(q, sizeof q, "/proc/%d/ns/net", a); errno = 0; T("by its path", open(q, O_RDONLY) < 0 && errno == EACCES);
			snprintf(q, sizeof q, "/proc/%d/exe", a); errno = 0; T("the program", open(q, O_RDONLY) < 0 && errno == EACCES);
			snprintf(q, sizeof q, "/proc/%d/fd/0", a); errno = 0; T("an open file", open(q, O_RDONLY) < 0 && errno == EACCES);
			if (!i) T("unshare", !unshare(CLONE_NEWUSER | CLONE_NEWNS));
		}
		exit(bad);
	}
	waitpid(p, &st, 0); bad += WEXITSTATUS(st);
	kill(a, 9); waitpid(a, &st, 0); errno = 0; T("ended", openat(fd, "net", O_PATH) < 0 && errno == ENOENT); close(fd);
}
static void procdir(int ns) {
	printf("-- a directory of /proc from before%s\n", ns ? ", in a pid namespace" : "");
	pid_t a = fork(); if (!a) { for (;;) pause(); }
	char pa[64]; snprintf(pa, sizeof pa, "/proc/%d/ns", a);
	int fd = open(pa, O_RDONLY | O_DIRECTORY | O_CLOEXEC); T("open", fd >= 0);
	later(fd, "before");
	int pp[2]; pipe(pp);
	pid_t p = fork(); int st;
	if (!p) {
		bad = 0;
		T("unshare", !unshare(CLONE_NEWNS | CLONE_NEWIPC | CLONE_NEWUTS | (ns ? CLONE_NEWPID : 0)));
		later(fd, "after unshare");
		mount("", "/", "", MS_UNBINDABLE | MS_REC, 0);
		T("own root", !mount("", "/tmp", "tmpfs", MS_NODEV | MS_NOEXEC | MS_NOSUID | MS_RDONLY, "nr_inodes=2,nr_blocks=0") && !chdir("/tmp") && !syscall(SYS_pivot_root, ".", ".") && !umount2(".", MNT_DETACH));
		later(fd, "after pivot_root");
		pid_t c = fork(); int s2;
		if (!c) {
			bad = 0; later(fd, "in the child");
			char x; close(pp[1]); read(pp[0], &x, 1);
			errno = 0; T("gone with the process", openat(fd, "net", O_PATH) < 0 && errno == ENOENT);
			_exit(bad);
		}
		close(pp[1]); waitpid(c, &s2, 0); exit(bad + WEXITSTATUS(s2));
	}
	close(pp[0]); usleep(300000); kill(a, 9); waitpid(a, &st, 0); close(pp[1]);
	waitpid(p, &st, 0); bad += WEXITSTATUS(st); close(fd);
}

static void caps(const char *self) {
	printf("-- file capabilities\n");
	char cmd[300]; snprintf(cmd, sizeof cmd, "cp %s /tmp/capprog && chmod 755 /tmp/capprog", self); system(cmd);
	uint32_t v[5] = { 0x02000001, 1u << 10, 0, 0, 0 }; // CAP_NET_BIND_SERVICE
	T("set", !setxattr("/tmp/capprog", "security.capability", v, 20, 0));
	uint32_t w[6]; T("get", getxattr("/tmp/capprog", "security.capability", w, 24) == 20 && !memcmp(v, w, 20));
	pid_t p = fork(); int st;
	if (!p) { if (setgid(1000) || setuid(1000)) exit(9); execl("/tmp/capprog", "capprog", "caps", (char *)0); exit(8); }
	waitpid(p, &st, 0); T("an ordinary user has it", WIFEXITED(st) && WEXITSTATUS(st) == 0);
	put("/tmp/capprog.x", "x"); int fd = open("/tmp/capprog", O_WRONLY | O_APPEND); write(fd, "x", 1); close(fd);
	errno = 0; T("a changed file has none", getxattr("/tmp/capprog", "security.capability", w, 24) < 0 && errno == ENODATA);
	unlink("/tmp/capprog"); unlink("/tmp/capprog.x");
}

int main(int n, char **a) {
	setvbuf(stdout, 0, _IOLBF, 0);
	if (n > 1 && !strcmp(a[1], "caps")) {
		char line[200]; FILE *f = fopen("/proc/self/status", "r"); unsigned long e = 0; while (f && fgets(line, sizeof line, f)) sscanf(line, "CapEff: %lx", &e);
		return e == 1ul << 10 ? 0 : 1;
	}
	calls("root", 0);
	pid_t p = fork(); int st; if (!p) { bad = 0; T("mount namespace", !unshare(CLONE_NEWNS)); calls("root, mount namespace of its own", 1); exit(bad); }
	waitpid(p, &st, 0); bad += WEXITSTATUS(st);
	user();
	procdir(0); procdir(1); notours();
	caps(a[0]);
	printf(bad ? "%d BAD\n" : "all ok\n", bad);
	return bad != 0;
}
