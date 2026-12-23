/* A graphical Windows program for Wine and ProtonTNU on FreeTNU.
 *   wingfx.exe gdi [seconds]                      a window drawn with GDI, read back with GetPixel
 *   wingfx.exe d3d11 [seconds] [draws] [w] [h]    a Direct3D 11 swap chain: rotating triangles, frame rate,
 *                                                 the centre pixel read back through a staging texture
 *   wingfx.exe sync [rounds]                      two threads passing an event back and forth (what esync and
 *                                                 fsync speed up), a contended mutex: operations per second
 * Each mode prints "GFX-OK <mode> ..." when what it drew or measured is right.
 *   zig cc -target x86_64-windows-gnu -O1 -o wingfx64.exe wingfx.c -lgdi32 -luser32 -ld3d11 -ld3dcompiler_47 -ldxgi -ldxguid
 *   zig cc -target x86-windows-gnu    -O1 -o wingfx32.exe wingfx.c -lgdi32 -luser32 -ld3d11 -ld3dcompiler_47 -ldxgi -ldxguid */
#define COBJMACROS
#include <windows.h>
#include <d3d11.h>
#include <d3dcompiler.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static int painted;

static void paint(HDC dc) {
    RECT r = {0, 0, 640, 480};
    HBRUSH b = CreateSolidBrush(RGB(24, 28, 48)); FillRect(dc, &r, b); DeleteObject(b);
    for (int i = 0; i < 8; i++) {           /* a row of colour bars */
        RECT c = {40 + i * 70, 40, 40 + i * 70 + 60, 140};
        b = CreateSolidBrush(RGB(i & 1 ? 230 : 40, i & 2 ? 200 : 60, i & 4 ? 240 : 50)); FillRect(dc, &c, b); DeleteObject(b);
    }
    HPEN pen = CreatePen(PS_SOLID, 4, RGB(255, 200, 0)); HGDIOBJ op = SelectObject(dc, pen);
    b = CreateSolidBrush(RGB(0, 150, 136)); HGDIOBJ ob = SelectObject(dc, b);
    Ellipse(dc, 60, 180, 260, 380);
    POINT tri[3] = {{330, 380}, {450, 180}, {570, 380}};
    Polygon(dc, tri, 3);
    SelectObject(dc, ob); DeleteObject(b); SelectObject(dc, op); DeleteObject(pen);
    HFONT f = CreateFontA(28, 0, 0, 0, FW_BOLD, 0, 0, 0, ANSI_CHARSET, 0, 0, ANTIALIASED_QUALITY, 0, "Tahoma");
    HGDIOBJ of = SelectObject(dc, f);
    SetBkMode(dc, TRANSPARENT); SetTextColor(dc, RGB(240, 240, 240));
    const char *s = "Win32 + GDI on FreeTNU";
    TextOutA(dc, 150, 410, s, (int)strlen(s));
    SelectObject(dc, of); DeleteObject(f);
}

static LRESULT CALLBACK wndproc(HWND h, UINT m, WPARAM w, LPARAM l) {
    switch (m) {
    case WM_PAINT: { PAINTSTRUCT ps; HDC dc = BeginPaint(h, &ps); paint(dc); EndPaint(h, &ps); painted++; return 0; }
    case WM_ERASEBKGND: return 1;
    case WM_DESTROY: PostQuitMessage(0); return 0;
    }
    return DefWindowProcA(h, m, w, l);
}

static HWND window(const char *title, int w, int h) {
    WNDCLASSA wc = {0};
    wc.lpfnWndProc = wndproc; wc.hInstance = GetModuleHandleA(0); wc.lpszClassName = "wingfx"; wc.hCursor = LoadCursorA(0, (LPCSTR)IDC_ARROW);
    RegisterClassA(&wc);
    RECT r = {0, 0, w, h}; AdjustWindowRect(&r, WS_OVERLAPPEDWINDOW, FALSE);
    HWND hw = CreateWindowExA(0, "wingfx", title, WS_OVERLAPPEDWINDOW, 60, 40, r.right - r.left, r.bottom - r.top, 0, 0, wc.hInstance, 0);
    if (hw) { ShowWindow(hw, SW_SHOW); UpdateWindow(hw); }
    return hw;
}

static void pump(void) { MSG m; while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE)) { TranslateMessage(&m); DispatchMessageA(&m); } }

static int gdi(double seconds) {
    HWND hw = window("FreeTNU GDI test", 640, 480);
    if (!hw) { printf("FAIL CreateWindow: %lu\n", GetLastError()); return 1; }
    DWORD t0 = GetTickCount();
    while (!painted && GetTickCount() - t0 < 20000) { pump(); Sleep(10); }
    HDC dc = GetDC(hw);
    COLORREF bar = GetPixel(dc, 40 + 3 * 70 + 30, 90), disc = GetPixel(dc, 160, 280), bg = GetPixel(dc, 5, 5);
    ReleaseDC(hw, dc);
    int ok = painted && bar == RGB(230, 200, 50) && disc == RGB(0, 150, 136) && bg == RGB(24, 28, 48);
    printf("gdi: painted %d time(s), pixels bar=%06lx disc=%06lx background=%06lx\n", painted, (unsigned long)bar, (unsigned long)disc, (unsigned long)bg);
    fflush(stdout);
    while (GetTickCount() - t0 < (DWORD)(seconds * 1000)) { pump(); Sleep(20); }
    DestroyWindow(hw);
    if (ok) printf("GFX-OK gdi\n"); else printf("GFX-FAIL gdi\n");
    return !ok;
}

static const char hlsl[] =
    "cbuffer C : register(b0) { float4 p; };\n"
    "struct VI { float3 pos : POSITION; float3 col : COLOR; };\n"
    "struct VO { float4 pos : SV_POSITION; float3 col : COLOR; };\n"
    "VO vs(VI i) { VO o; float s = sin(p.x), c = cos(p.x);\n"
    "  o.pos = float4((i.pos.x * c - i.pos.y * s) * p.w + p.y, (i.pos.x * s + i.pos.y * c) * p.w * 1.6 + p.z, 0.5, 1); o.col = i.col; return o; }\n"
    "float4 ps(VO i) : SV_TARGET { float3 c = i.col;\n"
    "  c = frac(c * 1.7 + sin(c.zxy * 3.1) * 0.25 + 0.1); c = frac(c * 1.3 + cos(c.yzx * 2.3) * 0.25 + 0.2);\n"
    "  return float4(lerp(i.col, c, 0.35), 1); }\n";

#define HR(what, e) do { HRESULT hr_ = (e); if (FAILED(hr_)) { printf("FAIL %s: 0x%08lx\n", what, (unsigned long)hr_); fflush(stdout); return 1; } } while (0)

static int d3d11(double seconds, int draws, int w, int h) {
    HWND hw = window("FreeTNU Direct3D 11 test", w, h);
    if (!hw) { printf("FAIL CreateWindow: %lu\n", GetLastError()); return 1; }
    DXGI_SWAP_CHAIN_DESC sd = {0};
    sd.BufferCount = 2; sd.BufferDesc.Width = w; sd.BufferDesc.Height = h; sd.BufferDesc.Format = DXGI_FORMAT_R8G8B8A8_UNORM;
    sd.BufferUsage = DXGI_USAGE_RENDER_TARGET_OUTPUT; sd.OutputWindow = hw; sd.SampleDesc.Count = 1; sd.Windowed = TRUE;
    D3D_FEATURE_LEVEL want[] = {D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_10_0}, got = 0;
    IDXGISwapChain *sc = 0; ID3D11Device *dev = 0; ID3D11DeviceContext *ctx = 0;
    HR("D3D11CreateDeviceAndSwapChain", D3D11CreateDeviceAndSwapChain(0, D3D_DRIVER_TYPE_HARDWARE, 0, 0, want, 3, D3D11_SDK_VERSION, &sd, &sc, &dev, &got, &ctx));
    char name[160] = "?";
    { IDXGIDevice *gd = 0; IDXGIAdapter *ad = 0; DXGI_ADAPTER_DESC d;
      if (SUCCEEDED(ID3D11Device_QueryInterface(dev, &IID_IDXGIDevice, (void **)&gd)) && SUCCEEDED(IDXGIDevice_GetAdapter(gd, &ad)) && SUCCEEDED(IDXGIAdapter_GetDesc(ad, &d)))
          WideCharToMultiByte(CP_UTF8, 0, d.Description, -1, name, sizeof name, 0, 0);
      if (ad) IDXGIAdapter_Release(ad);
      if (gd) IDXGIDevice_Release(gd); }
    /* DXVK's d3d11.dll is a native DLL in Proton's prefix; WineD3D's is Wine's builtin */
    const char *impl = GetModuleHandleA("wined3d.dll") ? "WineD3D" : "DXVK or another native d3d11.dll";
    printf("d3d11: adapter \"%s\", feature level 0x%x, %s, %dx%d, %d draw(s) per frame\n", name, (unsigned)got, impl, w, h, draws); fflush(stdout);

    ID3D11Texture2D *back = 0; ID3D11RenderTargetView *rtv = 0;
    HR("GetBuffer", IDXGISwapChain_GetBuffer(sc, 0, &IID_ID3D11Texture2D, (void **)&back));
    HR("CreateRenderTargetView", ID3D11Device_CreateRenderTargetView(dev, (ID3D11Resource *)back, 0, &rtv));
    ID3DBlob *vsb = 0, *psb = 0, *err = 0;
    if (FAILED(D3DCompile(hlsl, sizeof hlsl - 1, "wingfx", 0, 0, "vs", "vs_4_0", 0, 0, &vsb, &err))) { printf("FAIL D3DCompile vs: %s\n", err ? (char *)ID3D10Blob_GetBufferPointer(err) : "?"); return 1; }
    if (FAILED(D3DCompile(hlsl, sizeof hlsl - 1, "wingfx", 0, 0, "ps", "ps_4_0", 0, 0, &psb, &err))) { printf("FAIL D3DCompile ps: %s\n", err ? (char *)ID3D10Blob_GetBufferPointer(err) : "?"); return 1; }
    ID3D11VertexShader *vs = 0; ID3D11PixelShader *ps = 0; ID3D11InputLayout *il = 0;
    HR("CreateVertexShader", ID3D11Device_CreateVertexShader(dev, ID3D10Blob_GetBufferPointer(vsb), ID3D10Blob_GetBufferSize(vsb), 0, &vs));
    HR("CreatePixelShader", ID3D11Device_CreatePixelShader(dev, ID3D10Blob_GetBufferPointer(psb), ID3D10Blob_GetBufferSize(psb), 0, &ps));
    D3D11_INPUT_ELEMENT_DESC ied[] = {
        {"POSITION", 0, DXGI_FORMAT_R32G32B32_FLOAT, 0, 0, D3D11_INPUT_PER_VERTEX_DATA, 0},
        {"COLOR", 0, DXGI_FORMAT_R32G32B32_FLOAT, 0, 12, D3D11_INPUT_PER_VERTEX_DATA, 0}};
    HR("CreateInputLayout", ID3D11Device_CreateInputLayout(dev, ied, 2, ID3D10Blob_GetBufferPointer(vsb), ID3D10Blob_GetBufferSize(vsb), &il));
    static const float verts[] = {0.0f, 0.5f, 0, 1, 0.1f, 0.1f, 0.45f, -0.3f, 0, 0.1f, 1, 0.1f, -0.45f, -0.3f, 0, 0.1f, 0.1f, 1};
    D3D11_BUFFER_DESC bd = {0}; bd.ByteWidth = sizeof verts; bd.BindFlags = D3D11_BIND_VERTEX_BUFFER;
    D3D11_SUBRESOURCE_DATA init = {verts, 0, 0};
    ID3D11Buffer *vb = 0, *cb = 0;
    HR("CreateBuffer(vertex)", ID3D11Device_CreateBuffer(dev, &bd, &init, &vb));
    D3D11_BUFFER_DESC cd = {0}; cd.ByteWidth = 16; cd.BindFlags = D3D11_BIND_CONSTANT_BUFFER;
    HR("CreateBuffer(constant)", ID3D11Device_CreateBuffer(dev, &cd, 0, &cb));
    D3D11_VIEWPORT vp = {0, 0, (float)w, (float)h, 0, 1};
    UINT stride = 24, off = 0;

    LARGE_INTEGER fr, t0, t; QueryPerformanceFrequency(&fr); QueryPerformanceCounter(&t0);
    int frames = 0; double el = 0;
    for (;;) {
        pump();
        QueryPerformanceCounter(&t); el = (double)(t.QuadPart - t0.QuadPart) / (double)fr.QuadPart;
        if (el >= seconds && frames >= 3) break;
        float clear[4] = {0.05f, 0.07f, 0.12f, 1};
        ID3D11DeviceContext_OMSetRenderTargets(ctx, 1, &rtv, 0);
        ID3D11DeviceContext_RSSetViewports(ctx, 1, &vp);
        ID3D11DeviceContext_ClearRenderTargetView(ctx, rtv, clear);
        ID3D11DeviceContext_IASetInputLayout(ctx, il);
        ID3D11DeviceContext_IASetPrimitiveTopology(ctx, D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        ID3D11DeviceContext_IASetVertexBuffers(ctx, 0, 1, &vb, &stride, &off);
        ID3D11DeviceContext_VSSetShader(ctx, vs, 0, 0);
        ID3D11DeviceContext_PSSetShader(ctx, ps, 0, 0);
        ID3D11DeviceContext_VSSetConstantBuffers(ctx, 0, 1, &cb);
        for (int i = 0; i < draws; i++) {
            /* the first triangle is large and centred (the read-back looks at it); the others are spread around */
            float p[4] = {(float)el * 0.8f + (float)i, 0, 0, 1.4f};
            if (i) { p[1] = (float)((i * 37) % 100) / 50.0f - 1.0f; p[2] = (float)((i * 61) % 100) / 50.0f - 1.0f; p[3] = 0.7f; }
            if (!i) p[0] = 0;
            ID3D11DeviceContext_UpdateSubresource(ctx, (ID3D11Resource *)cb, 0, 0, p, 0, 0);
            ID3D11DeviceContext_Draw(ctx, 3, 0);
        }
        if (frames == 2) {      /* read the centre pixel back before presenting */
            D3D11_TEXTURE2D_DESC td; ID3D11Texture2D_GetDesc(back, &td);
            td.Usage = D3D11_USAGE_STAGING; td.BindFlags = 0; td.CPUAccessFlags = D3D11_CPU_ACCESS_READ; td.MiscFlags = 0;
            ID3D11Texture2D *st = 0; D3D11_MAPPED_SUBRESOURCE mp;
            HR("CreateTexture2D(staging)", ID3D11Device_CreateTexture2D(dev, &td, 0, &st));
            ID3D11DeviceContext_CopyResource(ctx, (ID3D11Resource *)st, (ID3D11Resource *)back);
            HR("Map", ID3D11DeviceContext_Map(ctx, (ID3D11Resource *)st, 0, D3D11_MAP_READ, 0, &mp));
            const unsigned char *px = (const unsigned char *)mp.pData + (size_t)(h / 2) * mp.RowPitch + (size_t)(w / 2) * 4;
            const unsigned char *co = (const unsigned char *)mp.pData + 4 * mp.RowPitch + 16;
            int inside = px[0] + px[1] + px[2] > 120, corner = co[0] < 30 && co[1] < 40 && co[2] < 50;
            printf("d3d11: centre pixel %02x%02x%02x, corner %02x%02x%02x\n", px[0], px[1], px[2], co[0], co[1], co[2]); fflush(stdout);
            ID3D11DeviceContext_Unmap(ctx, (ID3D11Resource *)st, 0); ID3D11Texture2D_Release(st);
            if (!inside || !corner) { printf("GFX-FAIL d3d11 (wrong pixels)\n"); return 1; }
        }
        HR("Present", IDXGISwapChain_Present(sc, 0, 0));
        frames++;
    }
    printf("d3d11: %d frames in %.2f s\n", frames, el);
    printf("GFX-OK d3d11 fps=%.2f\n", frames / el);
    fflush(stdout);
    return 0;
}

/* ---- synchronisation benchmark ---- */
static HANDLE ping, pong, mtx; static int rounds; static volatile LONG shared;
static DWORD WINAPI ponger(LPVOID p) { (void)p; for (int i = 0; i < rounds; i++) { WaitForSingleObject(ping, INFINITE); SetEvent(pong); } return 0; }
static DWORD WINAPI locker(LPVOID p) { (void)p; for (int i = 0; i < rounds; i++) { WaitForSingleObject(mtx, INFINITE); shared++; ReleaseMutex(mtx); } return 0; }

static int sync_bench(int n) {
    rounds = n;
    LARGE_INTEGER fr, a, b; QueryPerformanceFrequency(&fr);
    ping = CreateEventA(0, FALSE, FALSE, 0); pong = CreateEventA(0, FALSE, FALSE, 0);
    HANDLE t = CreateThread(0, 0, ponger, 0, 0, 0);
    QueryPerformanceCounter(&a);
    for (int i = 0; i < n; i++) { SetEvent(ping); WaitForSingleObject(pong, INFINITE); }
    QueryPerformanceCounter(&b);
    WaitForSingleObject(t, INFINITE);
    double s1 = (double)(b.QuadPart - a.QuadPart) / (double)fr.QuadPart;
    mtx = CreateMutexA(0, FALSE, 0);
    HANDLE th[4];
    QueryPerformanceCounter(&a);
    for (int i = 0; i < 4; i++) th[i] = CreateThread(0, 0, locker, 0, 0, 0);
    WaitForMultipleObjects(4, th, TRUE, INFINITE);
    QueryPerformanceCounter(&b);
    double s2 = (double)(b.QuadPart - a.QuadPart) / (double)fr.QuadPart;
    /* waiting on an object that is already signalled: no sleep, only the cost of the call */
    HANDLE man = CreateEventA(0, TRUE, TRUE, 0);
    QueryPerformanceCounter(&a);
    for (int i = 0; i < n * 4; i++) WaitForSingleObject(man, 0);
    QueryPerformanceCounter(&b);
    double s3 = (double)(b.QuadPart - a.QuadPart) / (double)fr.QuadPart;
    int ok = shared == 4 * n;
    printf("sync: event ping-pong %.0f round trips/s, contended mutex %.0f lock+unlock/s, signalled wait %.0f calls/s\n", n / s1, 4.0 * n / s2, 4.0 * n / s3);
    printf(ok ? "GFX-OK sync pingpong=%.0f mutex=%.0f wait=%.0f\n" : "GFX-FAIL sync %.0f %.0f %.0f\n", n / s1, 4.0 * n / s2, 4.0 * n / s3);
    return !ok;
}

int main(int argc, char **argv) {
    const char *mode = argc > 1 ? argv[1] : "gdi";
    setvbuf(stdout, 0, _IONBF, 0);
    if (!strcmp(mode, "gdi")) return gdi(argc > 2 ? atof(argv[2]) : 5);
    if (!strcmp(mode, "d3d11")) return d3d11(argc > 2 ? atof(argv[2]) : 10, argc > 3 ? atoi(argv[3]) : 1, argc > 4 ? atoi(argv[4]) : 640, argc > 5 ? atoi(argv[5]) : 480);
    if (!strcmp(mode, "sync")) return sync_bench(argc > 2 ? atoi(argv[2]) : 20000);
    printf("usage: wingfx gdi [seconds] | d3d11 [seconds] [draws] [w] [h] | sync [rounds]\n");
    return 2;
}
