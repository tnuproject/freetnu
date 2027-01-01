/* apart PROGRAM ...: runs it with mounts of its own, as services and containers are. */
#define _GNU_SOURCE
#include <sched.h>
#include <stdio.h>
#include <sys/mount.h>
#include <unistd.h>
int main(int n, char **v) {
    if (n < 2 || unshare(CLONE_NEWNS) || mount(0, "/", 0, MS_REC | MS_PRIVATE, 0)) { perror("apart"); return 1; }
    execvp(v[1], v + 1); perror(v[1]); return 127;
}
