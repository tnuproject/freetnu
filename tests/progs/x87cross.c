/* A long double stored across a page boundary: half goes to each of the two
 * pages the program sees, wherever they are in memory. (QEMU's emulated CPU
 * gets this wrong up to at least one release: it writes on into the page that
 * follows in physical memory, whoever owns it. "x87cross: emulator bug" says
 * that a machine cannot be used to look for memory corruption.) */
#include <stdio.h>
#include <string.h>
#include <sys/mman.h>
int main(void) {
    int bad = 0;
    for (int off = 1; off < 10; off++) {
        /* touched in the wrong order, so that they do not follow each other */
        unsigned char *p = mmap(0, 3 * 4096, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
        p[8192] = 1; p[4096] = 1; p[0] = 1; p[4096] = 0;
        long double v = 1e17L;
        unsigned char want[16];
        memcpy(want, &v, 10);
        __asm__ volatile("fldt %1; fstpt (%0)" : : "r"(p + 4096 - off), "m"(v) : "memory", "st");
        if (memcmp(p + 4096 - off, want, 10)) { bad++; printf("off %d wrong\n", off); }
        munmap(p, 3 * 4096);
    }
    puts(bad ? "x87cross: emulator bug" : "x87cross: ok");
    return bad != 0;
}
