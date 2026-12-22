/* A Windows program for Wine on FreeTNU: what a game launcher does first.
 * Threads, events, file and registry I/O, virtual memory, time, a pipe to a
 * child process, sockets. Prints one line per check and "WIN-OK n/n".
 *   zig cc -target x86_64-windows-gnu -O1 -o winbasic64.exe winbasic.c -lws2_32 -ladvapi32
 *   zig cc -target x86-windows-gnu    -O1 -o winbasic32.exe winbasic.c -lws2_32 -ladvapi32 */
#include <winsock2.h>
#include <windows.h>
#include <stdio.h>
#include <string.h>

static int ran, failed;
static void check(const char *name, int ok) { ran++; if (!ok) failed++; printf("%s %s\n", ok ? "ok  " : "FAIL", name); fflush(stdout); }

static volatile LONG counter;
static HANDLE ev;
static DWORD WINAPI worker(LPVOID p) {
    for (int i = 0; i < 100000; i++) InterlockedIncrement(&counter);
    if (p) SetEvent(ev);
    return 7;
}

int main(int argc, char **argv) {
    if (argc > 1 && !strcmp(argv[1], "child")) { char b[64]; DWORD n = 0; ReadFile(GetStdHandle(STD_INPUT_HANDLE), b, sizeof b, &n, 0); printf("child got %.*s\n", (int)n, b); return 42; }
    printf("%d-bit, Windows %lu.%lu\n", (int)sizeof(void *) * 8, (unsigned long)LOBYTE(LOWORD(GetVersion())), (unsigned long)HIBYTE(LOWORD(GetVersion())));

    /* threads and events */
    ev = CreateEventA(0, FALSE, FALSE, 0);
    HANDLE t[8];
    for (int i = 0; i < 8; i++) t[i] = CreateThread(0, 0, worker, i == 7 ? (void *)1 : 0, 0, 0);
    check("event from a thread", WaitForSingleObject(ev, 20000) == WAIT_OBJECT_0);
    check("8 threads joined", WaitForMultipleObjects(8, t, TRUE, 20000) == WAIT_OBJECT_0);
    DWORD code = 0; GetExitCodeThread(t[0], &code);
    check("thread exit code and atomics", code == 7 && counter == 800000);

    /* files */
    char dir[MAX_PATH], path[MAX_PATH]; GetTempPathA(sizeof dir, dir); snprintf(path, sizeof path, "%swinbasic.tmp", dir);
    HANDLE f = CreateFileA(path, GENERIC_READ | GENERIC_WRITE, 0, 0, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, 0);
    DWORD n = 0; char buf[32] = {0};
    int ok = f != INVALID_HANDLE_VALUE && WriteFile(f, "freetnu", 7, &n, 0) && n == 7 && SetFilePointer(f, 0, 0, FILE_BEGIN) == 0 && ReadFile(f, buf, 7, &n, 0) && !memcmp(buf, "freetnu", 7);
    HANDLE m = ok ? CreateFileMappingA(f, 0, PAGE_READWRITE, 0, 4096, 0) : 0;
    char *v = m ? MapViewOfFile(m, FILE_MAP_ALL_ACCESS, 0, 0, 4096) : 0;
    if (v) { v[100] = 'x'; ok = ok && !memcmp(v, "freetnu", 7); UnmapViewOfFile(v); } else ok = 0;
    if (m) CloseHandle(m);
    CloseHandle(f);
    check("file write, read, mapping", ok && GetFileAttributesA(path) != INVALID_FILE_ATTRIBUTES && DeleteFileA(path));

    /* memory */
    char *big = VirtualAlloc(0, 64 << 20, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
    DWORD old; ok = big != 0; if (ok) { big[0] = 1; big[(64 << 20) - 1] = 2; ok = VirtualProtect(big, 4096, PAGE_READONLY, &old) && VirtualFree(big, 0, MEM_RELEASE); }
    check("64 MiB VirtualAlloc, protect, free", ok);

    /* registry */
    HKEY k; DWORD val = 0x1234, sz = sizeof val, got = 0;
    ok = RegCreateKeyExA(HKEY_CURRENT_USER, "Software\\FreeTNU\\winbasic", 0, 0, 0, KEY_ALL_ACCESS, 0, &k, 0) == 0
        && RegSetValueExA(k, "v", 0, REG_DWORD, (BYTE *)&val, sizeof val) == 0 && RegQueryValueExA(k, "v", 0, 0, (BYTE *)&got, &sz) == 0 && got == val;
    check("registry", ok);

    /* time */
    LARGE_INTEGER a, b, fr; QueryPerformanceFrequency(&fr); QueryPerformanceCounter(&a); Sleep(100); QueryPerformanceCounter(&b);
    double ms = (double)(b.QuadPart - a.QuadPart) * 1000.0 / (double)fr.QuadPart;
    check("Sleep(100) takes 90-400 ms", ms > 90 && ms < 400);

    /* a child process with a pipe on its standard input */
    SECURITY_ATTRIBUTES sa = { sizeof sa, 0, TRUE }; HANDLE rd, wr; CreatePipe(&rd, &wr, &sa, 0); SetHandleInformation(wr, HANDLE_FLAG_INHERIT, 0);
    STARTUPINFOA si = { sizeof si }; PROCESS_INFORMATION pi; si.dwFlags = STARTF_USESTDHANDLES; si.hStdInput = rd; si.hStdOutput = GetStdHandle(STD_OUTPUT_HANDLE); si.hStdError = GetStdHandle(STD_ERROR_HANDLE);
    char cmd[MAX_PATH + 16], self[MAX_PATH]; GetModuleFileNameA(0, self, sizeof self); snprintf(cmd, sizeof cmd, "\"%s\" child", self);
    ok = CreateProcessA(0, cmd, 0, 0, TRUE, 0, 0, 0, &si, &pi);
    if (ok) { WriteFile(wr, "hello", 5, &n, 0); CloseHandle(wr); ok = WaitForSingleObject(pi.hProcess, 30000) == WAIT_OBJECT_0 && GetExitCodeProcess(pi.hProcess, &code) && code == 42; }
    check("child process, pipe, exit code", ok);

    /* sockets on loopback */
    WSADATA w; WSAStartup(MAKEWORD(2, 2), &w);
    SOCKET l = socket(AF_INET, SOCK_STREAM, 0), c = socket(AF_INET, SOCK_STREAM, 0), s2 = INVALID_SOCKET;
    struct sockaddr_in ad = {0}; ad.sin_family = AF_INET; ad.sin_addr.s_addr = htonl(INADDR_LOOPBACK); int al = sizeof ad;
    ok = bind(l, (struct sockaddr *)&ad, sizeof ad) == 0 && listen(l, 1) == 0 && getsockname(l, (struct sockaddr *)&ad, &al) == 0
        && connect(c, (struct sockaddr *)&ad, sizeof ad) == 0 && (s2 = accept(l, 0, 0)) != INVALID_SOCKET && send(c, "ping", 4, 0) == 4 && recv(s2, buf, 4, 0) == 4 && !memcmp(buf, "ping", 4);
    check("TCP on loopback", ok);

    printf("WIN-%s %d/%d\n", failed ? "FAILED" : "OK", ran - failed, ran);
    return failed != 0;
}
