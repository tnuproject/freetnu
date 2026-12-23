// Writes and reads back a file on an SMB share (role "files").   smbio smb://127.0.0.1/share/x USER PASSWORD
// Links with the libsmbclient of universev2:
//   tar xf universev2/out/stable-x86_64/libsmbclient_*.tpkg -C DIR
//   zig cc -target x86_64-linux-musl -dynamic tests/qemu/smbio.c DIR/files/usr/lib/libsmbclient.so.0 -Wl,--allow-shlib-undefined -o DIR/smbio
#include <fcntl.h>
#include <errno.h>
#include <stdio.h>
#include <string.h>
#include <sys/types.h>
extern int smbc_init(void (*)(const char *, const char *, char *, int, char *, int, char *, int), int);
extern int smbc_open(const char *, int, mode_t);
extern ssize_t smbc_read(int, void *, size_t), smbc_write(int, const void *, size_t);
extern int smbc_close(int);
static const char *user, *pass;
static void auth(const char *srv, const char *shr, char *wg, int wl, char *un, int ul, char *pw, int pl) {
    (void)srv; (void)shr; (void)wg; (void)wl;
    snprintf(un, ul, "%s", user); snprintf(pw, pl, "%s", pass);
}
int main(int c, char **v) {
    if (c < 4) return 2;
    user = v[2]; pass = v[3];
    if (smbc_init(auth, 0) < 0) { perror("smbc_init"); return 1; }
    char out[] = "over the network", in[64] = "";
    int f = smbc_open(v[1], O_CREAT | O_TRUNC | O_WRONLY, 0644);
    if (f < 0) { printf("smbio: open for writing: %s\n", strerror(errno)); return 1; }
    if (smbc_write(f, out, sizeof out) != sizeof out) { perror("write"); return 1; }
    smbc_close(f);
    f = smbc_open(v[1], O_RDONLY, 0);
    if (f < 0 || smbc_read(f, in, sizeof in) != sizeof out || strcmp(in, out)) { perror("read back"); return 1; }
    smbc_close(f);
    puts("smbio: written and read back");
    return 0;
}
