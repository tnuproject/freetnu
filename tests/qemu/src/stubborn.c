/* A badly behaved daemon for the bootd tests.
 *   stubborn ignore      ignores SIGTERM: only SIGKILL ends it
 *   stubborn chatty      prints 200 KB a second (log rotation), prints on SIGHUP
 *   stubborn fail N      exits with status N after 100 ms
 * zig cc -target x86_64-linux-musl -static -O2 stubborn.c -o stubborn */
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

static volatile sig_atomic_t hup;
static void on_hup(int s) { (void)s; hup = 1; }

int main(int argc, char **argv) {
    const char *mode = argc > 1 ? argv[1] : "";
    setvbuf(stdout, NULL, _IOLBF, 0);
    if (!strcmp(mode, "fail")) { usleep(100000); puts("failing on purpose"); return argc > 2 ? atoi(argv[2]) : 1; }
    signal(SIGHUP, on_hup);
    if (!strcmp(mode, "ignore")) signal(SIGTERM, SIG_IGN);
    puts("up");
    for (unsigned long n = 0;; n++) {
        if (hup) { hup = 0; puts("reloaded"); }
        if (!strcmp(mode, "chatty")) for (int i = 0; i < 200; i++) printf("%010lu.%03d %s\n", n, i, "................................................................................");
        usleep(100000);
    }
}
