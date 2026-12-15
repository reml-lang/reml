#define WIN32_LEAN_AND_MEAN
#include <windows.h>

#include "platform.h"
#include <windowhost/win32.h>

#include <limits.h>
#include <math.h>
#include <stdlib.h>

typedef struct {
    wh_window *model;
    HWND window;
    bool destroying;
    bool fullscreen;
    WINDOWPLACEMENT placement;
    LONG_PTR style;
} win_window;

static const wchar_t window_class[] = L"WindowHostNativeWindow";
static volatile LONG ui_thread;
static bool registered;

static LRESULT CALLBACK dispatch(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam)
{
    if (message == WM_NCCREATE) {
        const CREATESTRUCTW *create = (const CREATESTRUCTW *)lparam;
        win_window *win = create->lpCreateParams;
        win->window = hwnd;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, (LONG_PTR)win);
    }
    win_window *win = (win_window *)GetWindowLongPtrW(hwnd, GWLP_USERDATA);
    if (!win || !win->model) return DefWindowProcW(hwnd, message, wparam, lparam);

    switch (message) {
        case WM_CLOSE:
            wh_window_request_close(win->model, NULL);
            return 0;
        case WM_ACTIVATE:
            wh_native_focus_changed(win->model, LOWORD(wparam) != WA_INACTIVE);
            break;
        case WM_SIZE:
            wh_native_minimized_changed(win->model, wparam == SIZE_MINIMIZED);
            if (wparam != SIZE_MINIMIZED) wh_native_metrics_changed(win->model);
            break;
        case WM_DPICHANGED: {
            const RECT *frame = (const RECT *)lparam;
            SetWindowPos(hwnd, NULL, frame->left, frame->top, frame->right - frame->left,
                         frame->bottom - frame->top, SWP_NOACTIVATE | SWP_NOZORDER);
            wh_native_metrics_changed(win->model);
            return 0;
        }
        case WM_DESTROY:
            win->destroying = true;
            wh_native_closed(win->model);
            break;
    }
    return DefWindowProcW(hwnd, message, wparam, lparam);
}

wh_result wh_win32_initialize(void)
{
    const LONG thread = (LONG)GetCurrentThreadId();
    const LONG previous = InterlockedCompareExchange(&ui_thread, thread, 0);
    if (previous && previous != thread) return WH_WRONG_THREAD;
    if (registered) return WH_OK;
    const WNDCLASSW cls = {
        .lpfnWndProc = dispatch, .hInstance = GetModuleHandleW(NULL),
        .hCursor = LoadCursorW(NULL, MAKEINTRESOURCEW(32512)),
        .hbrBackground = (HBRUSH)(COLOR_WINDOW + 1), .lpszClassName = window_class,
    };
    registered = RegisterClassW(&cls) != 0;
    return registered ? WH_OK : WH_PLATFORM_ERROR;
}

bool wh_platform_is_ui_thread(void)
{
    const LONG thread = InterlockedCompareExchange(&ui_thread, 0, 0);
    return !thread || (DWORD)thread == GetCurrentThreadId();
}

bool wh_platform_ready(void) { return registered; }

static unsigned window_dpi(HWND hwnd)
{
    const unsigned dpi = hwnd ? GetDpiForWindow(hwnd) : GetDpiForSystem();
    return dpi ? dpi : USER_DEFAULT_SCREEN_DPI;
}

static bool frame_for_content(double width, double height, DWORD style, DWORD extended, unsigned dpi, RECT *frame)
{
    RECT border = {0};
    if (!AdjustWindowRectExForDpi(&border, style, FALSE, extended, dpi)) return false;
    const double x = ceil(width * dpi / 96.0) + border.right - border.left;
    const double y = ceil(height * dpi / 96.0) + border.bottom - border.top;
    if (x > INT_MAX || y > INT_MAX) return false;
    *frame = (RECT){0, 0, (LONG)x, (LONG)y};
    return true;
}

void *wh_platform_create(wh_window *model, const wh_window_options *options, void *platform_options)
{
    (void)platform_options;
    const DWORD style = options->owner ? (WS_POPUP | WS_CAPTION | WS_THICKFRAME | WS_SYSMENU) : WS_OVERLAPPEDWINDOW;
    const DWORD extended = options->owner ? WS_EX_TOOLWINDOW : 0;
    RECT frame;
    if (!frame_for_content(options->width, options->height, style, extended, window_dpi(NULL), &frame)) return NULL;
    const int chars = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, options->title, -1, NULL, 0);
    if (!chars || (size_t)chars > SIZE_MAX / sizeof(wchar_t)) return NULL;
    wchar_t *title = malloc((size_t)chars * sizeof(*title));
    win_window *win = calloc(1, sizeof(*win));
    if (!title || !win) {
        free(title);
        free(win);
        return NULL;
    }
    MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, options->title, -1, title, chars);
    win->model = model;
    const HWND owner = wh_win32_window(options->owner);
    RECT parent = {0};
    if (owner) GetWindowRect(owner, &parent);
    const HWND hwnd = CreateWindowExW(extended, window_class, title, style,
        owner ? parent.left + 24 : CW_USEDEFAULT, owner ? parent.top + 48 : CW_USEDEFAULT,
        frame.right, frame.bottom, owner,
        NULL, GetModuleHandleW(NULL), win);
    free(title);
    if (!hwnd) {
        free(win);
        return NULL;
    }
    return win;
}

void wh_platform_destroy(void *native) { free(native); }

void wh_platform_close(void *native)
{
    win_window *win = native;
    const HWND hwnd = win->window;
    win->model = NULL;
    win->window = NULL;
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
    if (!win->destroying) DestroyWindow(hwnd);
}

void wh_platform_set_shown(void *native, void *owner, bool shown)
{
    (void)owner;
    const win_window *win = native;
    ShowWindow(win->window, shown ? SW_SHOWNA : SW_HIDE);
}

void wh_platform_request_focus(void *native)
{
    const win_window *win = native;
    SetForegroundWindow(win->window);
}

void wh_platform_set_content_size(void *native, double width, double height)
{
    const HWND hwnd = ((win_window *)native)->window;
    RECT frame;
    if (frame_for_content(width, height, (DWORD)GetWindowLongPtrW(hwnd, GWL_STYLE),
            (DWORD)GetWindowLongPtrW(hwnd, GWL_EXSTYLE), window_dpi(hwnd), &frame))
        SetWindowPos(hwnd, NULL, 0, 0, frame.right, frame.bottom,
                     SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
}

wh_metrics wh_platform_metrics(void *native)
{
    const HWND hwnd = ((win_window *)native)->window;
    RECT client = {0};
    GetClientRect(hwnd, &client);
    const double scale = window_dpi(hwnd) / 96.0;
    return (wh_metrics){client.right / scale, client.bottom / scale,
                        (uint32_t)client.right, (uint32_t)client.bottom, scale};
}

void *wh_win32_window(const wh_window *window)
{
    const win_window *win = wh_live_native(window);
    return win ? win->window : NULL;
}

bool wh_win32_ui_thread(void)
{
    return wh_platform_is_ui_thread() && registered;
}

bool wh_win32_fullscreen(const wh_window *window)
{
    const win_window *win = wh_live_native(window);
    return win && win->fullscreen;
}

static bool set_style(HWND hwnd, LONG_PTR style)
{
    SetLastError(0);
    return SetWindowLongPtrW(hwnd, GWL_STYLE, style) || !GetLastError();
}

static bool restore_window(win_window *win)
{
    return set_style(win->window, win->style) &&
           SetWindowPlacement(win->window, &win->placement) &&
           SetWindowPos(win->window, NULL, 0, 0, 0, 0,
               SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOSIZE | SWP_NOMOVE | SWP_FRAMECHANGED);
}

wh_result wh_win32_set_fullscreen(wh_window *window, bool enabled)
{
    void *native;
    wh_result result = wh_native_for_mutation(window, &native);
    if (result != WH_OK) return result;
    win_window *win = native;
    HWND hwnd = win->window;
    if (!IsWindowVisible(hwnd) || IsIconic(hwnd)) return WH_INVALID_STATE;
    if (enabled == win->fullscreen) return WH_OK;
    if (enabled) {
        MONITORINFO info = {0};
        info.cbSize = sizeof(info);
        win->placement.length = sizeof(win->placement);
        win->style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        if (!win->style || !GetWindowPlacement(hwnd, &win->placement) ||
            !GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &info))
            return WH_PLATFORM_ERROR;
        const RECT r = info.rcMonitor;
        if (IsZoomed(hwnd)) ShowWindow(hwnd, SW_RESTORE);
        const LONG_PTR borderless = (GetWindowLongPtrW(hwnd, GWL_STYLE) &
                                     ~(LONG_PTR)WS_OVERLAPPEDWINDOW) | WS_POPUP;
        if (!set_style(hwnd, borderless) ||
            !SetWindowPos(hwnd, NULL, r.left, r.top, r.right - r.left, r.bottom - r.top,
                          SWP_NOACTIVATE | SWP_NOZORDER | SWP_FRAMECHANGED)) {
            restore_window(win);
            return WH_PLATFORM_ERROR;
        }
    } else if (!restore_window(win)) {
        return WH_PLATFORM_ERROR;
    }
    win->fullscreen = enabled;
    return WH_OK;
}

struct wh_win32_loop {
    HANDLE event;
    bool dispatching;
};

wh_result wh_win32_loop_open(wh_win32_loop **out)
{
    if (!out) return WH_INVALID_ARGUMENT;
    *out = NULL;
    if (!wh_win32_ui_thread()) return WH_WRONG_THREAD;
    wh_win32_loop *loop = calloc(1, sizeof(*loop));
    if (!loop) return WH_OUT_OF_MEMORY;
    loop->event = CreateEventW(NULL, FALSE, FALSE, NULL);
    if (!loop->event) {
        free(loop);
        return WH_PLATFORM_ERROR;
    }
    *out = loop;
    return WH_OK;
}

wh_result wh_win32_loop_wake(wh_win32_loop *loop)
{
    if (!loop) return WH_INVALID_ARGUMENT;
    return SetEvent(loop->event) ? WH_OK : WH_PLATFORM_ERROR;
}

wh_result wh_win32_loop_close(wh_win32_loop *loop)
{
    if (!loop) return WH_INVALID_ARGUMENT;
    if (!wh_win32_ui_thread()) return WH_WRONG_THREAD;
    if (loop->dispatching) return WH_BUSY;
    CloseHandle(loop->event);
    free(loop);
    return WH_OK;
}

wh_result wh_win32_loop_dispatch(wh_win32_loop *loop, int timeout_ms)
{
    if (!loop) return WH_INVALID_ARGUMENT;
    if (!wh_win32_ui_thread()) return WH_WRONG_THREAD;
    if (loop->dispatching) return WH_BUSY;
    loop->dispatching = true;
    DWORD status = MsgWaitForMultipleObjectsEx(1, &loop->event,
        timeout_ms < 0 ? INFINITE : (DWORD)timeout_ms, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
    wh_result result = status == WAIT_FAILED ? WH_PLATFORM_ERROR : WH_OK;
    /* 入力が絶えない場合にも固定更新と他スレッドの通知を処理する。 */
    if (status == WAIT_OBJECT_0 + 1) {
        MSG msg;
        for (int i = 0; i < 64 && PeekMessageW(&msg, NULL, 0, 0, PM_REMOVE); ++i) {
            if (msg.message == WM_QUIT) {
                PostQuitMessage((int)msg.wParam);
                result = WH_INVALID_STATE;
                break;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    loop->dispatching = false;
    return result;
}
