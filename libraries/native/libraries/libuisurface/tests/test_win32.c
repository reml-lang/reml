#define WIN32_LEAN_AND_MEAN
#include <windows.h>

#include <stdio.h>
#include <stdlib.h>
#include <uisurface/win32.h>

#define CHECK(condition) do { \
    if (!(condition)) { fprintf(stderr, "%d: %s\n", __LINE__, #condition); exit(1); } \
} while (0)

static void redraw(void *context, uisurface *surface, uisurface_result result)
{
    unsigned *calls = context;
    CHECK(result == UISURFACE_OK);
    ++*calls;
    const uisurface_metrics m = uisurface_get_metrics(surface);
    const size_t count = (size_t)m.pixel_width * m.pixel_height;
    uint8_t *pixels = malloc(count * 4);
    CHECK(pixels);
    for (size_t i = 0; i < count; ++i) {
        pixels[i * 4] = 28;
        pixels[i * 4 + 1] = 72;
        pixels[i * 4 + 2] = 120;
        pixels[i * 4 + 3] = 255;
    }
    CHECK(uisurface_update(surface, m.generation, NULL, pixels, m.pixel_width * 4, count * 4) == UISURFACE_OK);
    free(pixels);
}

static void verify_print(HWND window, uisurface_metrics metrics, uisurface_pixels patch)
{
    BITMAPINFO format = {.bmiHeader = {
        .biSize = sizeof(BITMAPINFOHEADER), .biWidth = (LONG)metrics.pixel_width,
        .biHeight = -(LONG)metrics.pixel_height, .biPlanes = 1, .biBitCount = 32, .biCompression = BI_RGB
    }};
    HDC target = CreateCompatibleDC(NULL);
    CHECK(target);
    void *bits;
    HBITMAP buffer = CreateDIBSection(target, &format, DIB_RGB_COLORS, &bits, NULL, 0);
    CHECK(buffer && bits);
    HGDIOBJ old = SelectObject(target, buffer);
    CHECK(old && old != HGDI_ERROR);
    SendMessageW(window, WM_PRINTCLIENT, (WPARAM)target, PRF_CLIENT);
    GdiFlush();
    const COLORREF blended = RGB(128 + 16, 32, 48);
    CHECK(GetPixel(target, patch.x, patch.y) == blended);
    CHECK(GetPixel(target, patch.x + patch.width - 1, patch.y + patch.height - 1) == blended);
    CHECK(GetPixel(target, patch.x - 1, patch.y) == RGB(28, 72, 120));
    CHECK(GetPixel(target, patch.x, patch.y + patch.height) == RGB(28, 72, 120));
    SelectObject(target, old);
    DeleteObject(buffer);
    DeleteDC(target);
}

/* What another thread sees on the window while it repaints. The picture covers
 * the sampled pixels, so the background behind it must never show through. */
typedef struct {
    HWND window;
    volatile LONG stop;
    long samples, bare;
} watcher;

static DWORD WINAPI watch(void *context)
{
    watcher *seen = context;
    HDC dc = GetDC(seen->window);
    if (!dc) return 1;
    while (!InterlockedCompareExchange(&seen->stop, 0, 0)) {
        const COLORREF color = GetPixel(dc, 100, 100);
        if (color == CLR_INVALID) continue;
        ++seen->samples;
        if (color != RGB(28, 72, 120)) ++seen->bare;
    }
    ReleaseDC(seen->window, dc);
    return 0;
}

static void verify_no_flicker(HWND window, uisurface *surface)
{
    uisurface_repaint(surface);
    UpdateWindow(window);
    watcher seen = {.window = window};
    HANDLE thread = CreateThread(NULL, 0, watch, &seen, 0, NULL);
    CHECK(thread);
    const ULONGLONG end = GetTickCount64() + 1000;
    unsigned paints = 0;
    while (GetTickCount64() < end) {
        uisurface_repaint(surface);
        UpdateWindow(window);
        GdiFlush();
        ++paints;
    }
    InterlockedExchange(&seen.stop, 1);
    CHECK(WaitForSingleObject(thread, 5000) == WAIT_OBJECT_0);
    CloseHandle(thread);
    printf("flicker: %u repaints, %ld samples, %ld without the picture\n", paints, seen.samples, seen.bare);
    fflush(stdout);
    CHECK(seen.samples > 100);
    CHECK(seen.bare == 0);
}

int main(void)
{
    CHECK(SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2));
    HINSTANCE module = GetModuleHandleW(NULL);
    const wchar_t *class_name = L"UISurfaceContractTest";
    const WNDCLASSW kind = {.lpfnWndProc = DefWindowProcW, .hInstance = module, .lpszClassName = class_name};
    CHECK(RegisterClassW(&kind));
    HWND window = CreateWindowExW(0, class_name, L"UI Surface Win32", WS_OVERLAPPEDWINDOW,
         CW_USEDEFAULT, CW_USEDEFAULT, 340, 250, NULL, NULL, module, NULL);
    CHECK(window);
    uisurface *surface = uisurface_create();
    uisurface *other = uisurface_create();
    CHECK(surface && other);
    unsigned calls = 0;
    const uisurface_win32_options options = {.background_rgb = 0x204060, .redraw = redraw, .context = &calls};
    CHECK(uisurface_win32_attach(surface, window, &options) == UISURFACE_OK);
    CHECK(uisurface_win32_attach(other, window, NULL) == UISURFACE_BUSY);
    CHECK(calls == 1);
    ShowWindow(window, SW_SHOWNOACTIVATE);
    UpdateWindow(window);
    ValidateRect(window, NULL);
    verify_no_flicker(window, surface);
    ValidateRect(window, NULL);
    const uisurface_metrics metrics = uisurface_get_metrics(surface);
    const uisurface_rect dirty = {24, 28, 16, 12};
    uisurface_pixels patch;
    CHECK(uisurface_project(surface, dirty, &patch) == UISURFACE_OK);
    const size_t count = (size_t)patch.width * patch.height;
    uint8_t *pixels = malloc(count * 4);
    CHECK(pixels);
    for (size_t i = 0; i < count; ++i) {
        pixels[i * 4] = 128;
        pixels[i * 4 + 1] = 0;
        pixels[i * 4 + 2] = 0;
        pixels[i * 4 + 3] = 128;
    }
    CHECK(uisurface_update(surface, metrics.generation, &dirty, pixels, patch.width * 4, count * 4) == UISURFACE_OK);
    free(pixels);
    RECT update;
    CHECK(GetUpdateRect(window, &update, FALSE));
    CHECK(update.left == (LONG)patch.x && update.top == (LONG)patch.y &&
          update.right == (LONG)(patch.x + patch.width) && update.bottom == (LONG)(patch.y + patch.height));
    UpdateWindow(window);
    CHECK(!GetUpdateRect(window, &update, FALSE));
    verify_print(window, metrics, patch);
    uisurface_repaint(surface);
    CHECK(GetUpdateRect(window, &update, FALSE));
    UpdateWindow(window);
    verify_print(window, metrics, patch);
    CHECK(SetWindowPos(window, NULL, 0, 0, 410, 280, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE));
    CHECK(calls > 1 && uisurface_get_metrics(surface).generation > metrics.generation);
    uisurface_detach(surface);
    CHECK(uisurface_win32_attach(surface, window, &options) == UISURFACE_OK);
    CHECK(DestroyWindow(window));
    uisurface_destroy(surface);
    uisurface_destroy(other);
    printf("Win32 %ux%u update at %.2fx, WM_PAINT, retained repaint, compositing, resize and detach passed\n",
           patch.width, patch.height, metrics.scale);
    return 0;
}
