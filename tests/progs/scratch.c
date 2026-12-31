#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <fcntl.h>
#include <errno.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <mqueue.h>
#include <sys/sysmacros.h>
static void show(const char *f, const char *k, int n) { char l[600]; FILE *p = fopen(f, "r"); int on = 0; if (!p) { printf("%s: %s\n", f, strerror(errno)); return; } while (fgets(l, sizeof l, p)) { if (strstr(l, k)) on = n; if (on-- > 0) fputs(l, stdout); } fclose(p); }
int main(int c, char **v) {
  char *b = mmap(0, 1 << 20, PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0); char k[40];
  printf("mlock %d\n", mlock(b, 1 << 20)); sprintf(k, "%lx-", (long)b); show("/proc/self/smaps", k, 24);
  struct statx x; int fd = open("tf", O_CREAT | O_RDWR, 0644);
  printf("statx %d mnt %llu dev %d:%d\n", statx(AT_FDCWD, "tf", 0, 0x17ff, &x), *(unsigned long long *)((char *)&x + 0x90), x.stx_dev_major, x.stx_dev_minor);
  show("/proc/self/mountinfo", " ", 1); sprintf(k, "/proc/self/fdinfo/%d", fd); show(k, ":", 1);
  FILE *f = fopen("/proc/sys/fs/mqueue/queues_max", "w"); fprintf(f, "1"); fclose(f);
  mqd_t q = mq_open("/one", O_CREAT | O_RDWR, 0700, 0); printf("one %d %d\n", q, errno);
  if (seteuid(65534)) perror("seteuid"); q = mq_open("/two", O_CREAT, 0700, 0); printf("two %d %s\n", q, strerror(errno));
  seteuid(0); mq_unlink("/one"); mq_unlink("/two"); return 0;
}
