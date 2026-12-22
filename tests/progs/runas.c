// runas UID COMMAND [ARGS]: run a command as an ordinary user, with no
// supplementary groups (the test images have no su or setpriv).
#define _GNU_SOURCE
#include <grp.h>
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>
int main(int c, char **v) {
    if (c < 3) { fprintf(stderr, "usage: runas UID COMMAND [ARGS]\n"); return 2; }
    int id = atoi(v[1]);
    if (setgroups(0, 0) || setresgid(id, id, id) || setresuid(id, id, id)) { perror("runas"); return 1; }
    execvp(v[2], v + 2);
    perror(v[2]);
    return 127;
}
