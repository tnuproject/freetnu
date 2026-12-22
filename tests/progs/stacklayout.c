/* The strings of a new program are where Linux puts them: argv[0] lowest,
 * each string right after the one before, the environment after the last
 * argument, AT_EXECFN above all. Wine's preloader and setproctitle() rely on
 * it. Runs itself again with known arguments.   prints "LAYOUT-OK" */
#include <elf.h>
#include <stdio.h>
#include <string.h>
#include <sys/auxv.h>
#include <unistd.h>

int main(int argc, char **argv, char **envp) {
    if (argc == 1) {
        char *a[] = { argv[0], "one", "", "three three", 0 }, *e[] = { "A=1", "EMPTY=", "LONG=xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx", 0 };
        execve("/proc/self/exe", a, e);
        perror("execve"); return 2;
    }
    int bad = 0;
    char *end = argv[0];
    for (int i = 0; i < argc; i++) {
        if (argv[i] != end) { printf("FAIL argv[%d] at %p, expected %p\n", i, (void *)argv[i], (void *)end); bad++; }
        end = argv[i] + strlen(argv[i]) + 1;
    }
    for (int i = 0; envp[i]; i++) {
        if (envp[i] != end) { printf("FAIL envp[%d] at %p, expected %p\n", i, (void *)envp[i], (void *)end); bad++; }
        end = envp[i] + strlen(envp[i]) + 1;
    }
    char *fn = (char *)getauxval(AT_EXECFN);
    if (!fn || fn < end) { printf("FAIL AT_EXECFN %p below the strings (%p)\n", (void *)fn, (void *)end); bad++; }
    if (argc != 4 || strcmp(argv[1], "one") || argv[2][0] || strcmp(argv[3], "three three") || strcmp(envp[0], "A=1") || !envp[2] || envp[3]) { printf("FAIL contents\n"); bad++; }
    /* what a process title change does: write over the whole block */
    memset(argv[0], 'x', (size_t)(end - argv[0] - 1));
    printf(bad ? "LAYOUT-FAILED %d\n" : "LAYOUT-OK %d-bit\n", bad ? bad : (int)sizeof(void *) * 8);
    return bad != 0;
}
