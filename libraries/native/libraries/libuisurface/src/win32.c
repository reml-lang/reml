#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <commctrl.h>

#include <uisurface/win32.h>
#include "internal.h"

#include <math.h>
#include <stdlib.h>

typedef struct {
    uisurface *surface;
    HWND window;
    HBRUSH background;
    uisurface_win32_options options;
    bool drawable;
} win_surface;

static LRESULT CALLBACK handle_message(HWND window, UINT message, WPARAM wparam, LPARAM lparam,
                                       UINT_PTR subclass, DWORD_PTR user);
static const unsigned subclass_id;
static const wchar_t window_slot[] = L"uisurface.win32.attachment";

static void invalidate(void *context, uisurface_pixels pixels)
{
    const win_surface *win = context;
    const RECT area = {(LONG)pixels.x, (LONG)pixels.y,
                       (LONG)(pixels.x + pixels.width), (LONG)(pixels.y + pixels.height)};
    InvalidateRect(win->window, &area, FALSE);
}

static void detach(void *context)
{
    win_surface *win = context;
    RemoveWindowSubclass(win->window, handle_message, (UINT_PTR)&subclass_id);
    RemovePropW(win->window, window_slot);
    DeleteObject(win->background);
    InvalidateRect(win->window, NULL, TRUE);
    free(win);
}

static const uisurface_backend backend = {invalidate, detach};

static double logical_extent(LONG pixels, double scale)
{
    const double points = pixels / scale;
    return ceil(points * scale) > pixels ? nextafter(points, 0) : points;
}

static void geometry(win_surface *win)
{
    RECT client;
    if (!GetClientRect(win->window, &client)) return;
    const UINT dpi = GetDpiForWindow(win->window);
    const double scale = (dpi ? dpi : USER_DEFAULT_SCREEN_DPI) / 96.0;
    const double width = logical_extent(client.right, scale);
    const double height = logical_extent(client.bottom, scale);
    const uisurface_metrics old = uisurface_get_metrics(win->surface);
    if (win->drawable && old.width == width && old.height == height && old.scale == scale) return;
    const uisurface_result result = uisurface_resize(win->surface, width, height, scale);
    win->drawable = result == UISURFACE_OK;
    if (win->options.redraw) win->options.redraw(win->options.context, win->surface, result);
}

static uint8_t composite(uint8_t source, uint8_t background, unsigned remaining)
{
    const unsigned value = source + (background * remaining + 127) / 255;
    return (uint8_t)(value > 255 ? 255 : value);
}

static void paint(win_surface *win, HDC dc, const RECT *dirty)
{
    const uisurface_metrics m = uisurface_get_metrics(win->surface);
    const RECT image_bounds = {0, 0, (LONG)m.pixel_width, (LONG)m.pixel_height};
    RECT area;
    uisurface_image image;
    if (!win->drawable || !IntersectRect(&area, dirty, &image_bounds) || !uisurface_get_image(win->surface, &image)) {
        FillRect(dc, dirty, win->background);
        return;
    }

    const LONG width = area.right - area.left, height = area.bottom - area.top;
    const size_t row = (size_t)width * 4;
    uint8_t *tile = malloc(row * (size_t)height);
    if (!tile) return;
    const uint32_t bg = win->options.background_rgb;
    for (LONG y = 0; y < height; ++y) {
        const uint8_t *rgba = image.rgba + (size_t)(area.top + y) * image.stride + (size_t)area.left * 4;
        uint8_t *bgra = tile + (size_t)y * row;
        for (LONG x = 0; x < width; ++x, rgba += 4, bgra += 4) {
            const unsigned remaining = 255u - rgba[3];
            bgra[0] = composite(rgba[2], (uint8_t)bg, remaining);
            bgra[1] = composite(rgba[1], (uint8_t)(bg >> 8), remaining);
            bgra[2] = composite(rgba[0], (uint8_t)(bg >> 16), remaining);
            bgra[3] = 0;
        }
    }
    BITMAPINFO bitmap = { .bmiHeader = {
        .biSize = sizeof(BITMAPINFOHEADER), .biWidth = width, .biHeight = -height,
        .biPlanes = 1, .biBitCount = 32, .biCompression = BI_RGB
    }};
    /* Only what the picture does not cover is filled. Filling under it first
     * would be seen until the picture arrives, as flicker. */
    if (!EqualRect(&area, dirty)) {
        const int saved = SaveDC(dc);
        if (saved) {
            ExcludeClipRect(dc, area.left, area.top, area.right, area.bottom);
            FillRect(dc, dirty, win->background);
            RestoreDC(dc, saved);
        }
    }
    StretchDIBits(dc, area.left, area.top, width, height, 0, 0, width, height,
                   tile, &bitmap, DIB_RGB_COLORS, SRCCOPY);
    free(tile);
}

static void draw(win_surface *win, HDC dc, const RECT *dirty)
{
    paint(win, dc, dirty);
    if (!win->options.draw_overlay) return;
    const int saved = SaveDC(dc);
    if (!saved) return;
    IntersectClipRect(dc, dirty->left, dirty->top, dirty->right, dirty->bottom);
    win->options.draw_overlay(win->options.context, dc);
    RestoreDC(dc, saved);
}

static LRESULT CALLBACK handle_message(HWND window, UINT message, WPARAM wparam, LPARAM lparam,
                                       UINT_PTR subclass, DWORD_PTR user)
{
    (void)subclass;
    win_surface *win = (win_surface *)user;
    switch (message) {
        case WM_SIZE:
        case WM_DPICHANGED:
        case WM_DPICHANGED_AFTERPARENT:
            geometry(win);
            break;
        case WM_ERASEBKGND:
            return 1;
        case WM_PAINT: {
            PAINTSTRUCT info = {0};
            HDC dc = BeginPaint(window, &info);
            if (dc) draw(win, dc, &info.rcPaint);
            EndPaint(window, &info);
            return 0;
        }
        case WM_PRINTCLIENT: {
            RECT area;
            if (wparam && GetClientRect(window, &area)) draw(win, (HDC)wparam, &area);
            return 0;
        }
        case WM_NCDESTROY:
            uisurface_detach(win->surface);
            break;
    }
    return DefSubclassProc(window, message, wparam, lparam);
}

uisurface_result uisurface_win32_attach(uisurface *surface, void *window, const uisurface_win32_options *options)
{
    HWND hwnd = window;
    if (!surface || !hwnd || GetWindowThreadProcessId(hwnd, NULL) != GetCurrentThreadId())
        return UISURFACE_INVALID_ARGUMENT;
    if (surface->backend || GetPropW(hwnd, window_slot))
        return UISURFACE_BUSY;

    win_surface *win = calloc(1, sizeof(*win));
    if (!win) return UISURFACE_OUT_OF_MEMORY;
    win->surface = surface;
    win->window = hwnd;
    if (options) win->options = *options;
    const uint32_t rgb = win->options.background_rgb;
    win->background = CreateSolidBrush(RGB(rgb >> 16, rgb >> 8, rgb));
    if (!win->background || !SetPropW(hwnd, window_slot, win) ||
        !SetWindowSubclass(hwnd, handle_message, (UINT_PTR)&subclass_id, (DWORD_PTR)win)) {
        RemovePropW(hwnd, window_slot);
        if (win->background) DeleteObject(win->background);
        free(win);
        return UISURFACE_INVALID_ARGUMENT;
    }
    surface->backend = &backend;
    surface->backend_context = win;
    geometry(win);
    InvalidateRect(hwnd, NULL, FALSE);
    return UISURFACE_OK;
}
