/* HWND を所有する窓と GDI の描画先に併設できる入力層。 */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <windowsx.h>
#include <commctrl.h>
#include <windowhost/input.h>
#include <windowhost/win32.h>
#include <math.h>
#include <stdlib.h>
#include <string.h>

struct wh_input {
    HWND hwnd;
    DWORD thread;
    wh_input_callbacks callbacks;
    wh_key_release release;
    void *data;
    wh_cursor_area *areas;
    size_t count;
    unsigned dispatch_depth;
    bool first, disposed;
    UINT delay, interval; /* Own repetition in milliseconds; zero for the system's. */
    WPARAM held;          /* The key being repeated, or zero. */
    LPARAM held_bits;
    bool held_system;
};

static const unsigned slot;

static double scale(HWND hwnd)
{
    UINT dpi = GetDpiForWindow(hwnd);
    return dpi ? dpi / 96.0 : 1.0;
}

static unsigned modifiers(void)
{
    return (GetKeyState(VK_SHIFT) < 0 ? WH_MOD_SHIFT : 0) |
           (GetKeyState(VK_CONTROL) < 0 ? WH_MOD_CONTROL : 0) |
           (GetKeyState(VK_MENU) < 0 ? WH_MOD_ALT : 0) |
           (GetKeyState(VK_LWIN) < 0 || GetKeyState(VK_RWIN) < 0 ? WH_MOD_SUPER : 0);
}

static wh_command command(WPARAM key, unsigned mods)
{
    if (mods & (WH_MOD_ALT | WH_MOD_SUPER)) return WH_COMMAND_NONE;
    const bool ctrl = (mods & WH_MOD_CONTROL) != 0;
    switch (key) {
    case VK_LEFT: return ctrl ? WH_COMMAND_MOVE_WORD_LEFT : WH_COMMAND_MOVE_LEFT;
    case VK_RIGHT: return ctrl ? WH_COMMAND_MOVE_WORD_RIGHT : WH_COMMAND_MOVE_RIGHT;
    case VK_UP: return WH_COMMAND_MOVE_UP;
    case VK_DOWN: return WH_COMMAND_MOVE_DOWN;
    case VK_HOME: return ctrl ? WH_COMMAND_MOVE_DOCUMENT_START : WH_COMMAND_MOVE_LINE_START;
    case VK_END: return ctrl ? WH_COMMAND_MOVE_DOCUMENT_END : WH_COMMAND_MOVE_LINE_END;
    case VK_PRIOR: return WH_COMMAND_PAGE_UP;
    case VK_NEXT: return WH_COMMAND_PAGE_DOWN;
    case VK_TAB: return (mods & WH_MOD_SHIFT) ? WH_COMMAND_BACKTAB : WH_COMMAND_TAB;
    case VK_BACK: return ctrl ? WH_COMMAND_DELETE_WORD_BACKWARD : WH_COMMAND_DELETE_BACKWARD;
    case VK_DELETE: return ctrl ? WH_COMMAND_DELETE_WORD_FORWARD : WH_COMMAND_DELETE_FORWARD;
    case VK_ESCAPE: return WH_COMMAND_CANCEL;
    case VK_RETURN: return WH_COMMAND_NEWLINE;
    }
    if (ctrl) switch (key) {
    case 'A': return WH_COMMAND_SELECT_ALL;
    case 'X': return WH_COMMAND_CUT;
    case 'C': return WH_COMMAND_COPY;
    case 'V': return WH_COMMAND_PASTE;
    case 'Y': return WH_COMMAND_REDO;
    case 'Z': return (mods & WH_MOD_SHIFT) ? WH_COMMAND_REDO : WH_COMMAND_UNDO;
    }
    return WH_COMMAND_NONE;
}

static bool keyboard(wh_input *in, WPARAM vk, LPARAM bits, bool down)
{
    char chars[65] = {0};
    WCHAR text[16];
    BYTE keys[256] = {0};
    /* 修飾キーとデッドキーの状態を変更せず、表示用の文字を得る。確定本文は IME が扱う。 */
    int n = ToUnicodeEx((UINT)vk, (unsigned)(bits >> 16) & 255u, keys, text, 16, 4, GetKeyboardLayout(0));
    if (n > 0 && n <= 16)
        WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, text, n, chars, 64, NULL, NULL);
    const wh_key key = {(uint16_t)vk, modifiers(), chars, down && (bits & (1L << 30)) != 0};
    if (!down) {
        if (in->release) in->release(in->data, &key);
        return false;
    }
    const wh_command action = command(vk, key.modifiers);
    const bool extend = (key.modifiers & WH_MOD_SHIFT) != 0;
    if (in->first && in->callbacks.key && in->callbacks.key(in->data, &key)) return true;
    if (!in->disposed && action && in->callbacks.command && in->callbacks.command(in->data, action, extend)) return true;
    return !in->disposed && !in->first && in->callbacks.key && in->callbacks.key(in->data, &key);
}

/* A reserved bit of a key message's lParam marks the repetitions made here. */
enum { OWN_REPEAT = 1 << 25 };

static void stop_repeat(wh_input *in)
{
    if (in->held && in->hwnd) KillTimer(in->hwnd, (UINT_PTR)&slot);
    in->held = 0;
}

/* True when a key press is the system's repetition and is not wanted. */
static bool repeat_filter(wh_input *in, UINT msg, WPARAM vk, LPARAM bits)
{
    if (!in->delay || vk == VK_PROCESSKEY) return false; /* The input method's keys stay the system's. */
    if (vk == VK_SHIFT || vk == VK_CONTROL || vk == VK_MENU) {
        if (!(bits & (1L << 30))) stop_repeat(in);
        return false;
    }
    if (bits & OWN_REPEAT) return false;
    if (bits & (1L << 30)) {
        /* The character the system translated it into goes with it. */
        MSG waiting;
        while (PeekMessageW(&waiting, in->hwnd, WM_CHAR, WM_DEADCHAR, PM_REMOVE)) {}
        while (PeekMessageW(&waiting, in->hwnd, WM_SYSCHAR, WM_SYSDEADCHAR, PM_REMOVE)) {}
        return true;
    }
    stop_repeat(in);
    in->held = vk;
    in->held_bits = bits;
    in->held_system = msg == WM_SYSKEYDOWN;
    SetTimer(in->hwnd, (UINT_PTR)&slot, in->delay, NULL);
    return false;
}

static void cursor(wh_input *in)
{
    POINT point;
    if (!GetCursorPos(&point) || !ScreenToClient(in->hwnd, &point)) return;
    double s = scale(in->hwnd), x = point.x / s, y = point.y / s;
    static const int ids[] = {32512, 32513, 32649, 32644, 32645};
    wh_cursor shape = in->count ? WH_CURSOR_ARROW : WH_CURSOR_TEXT;
    for (size_t i = in->count; i; --i) {
        const wh_cursor_area *a = &in->areas[i-1];
        if (x >= a->x && x < a->x+a->width && y >= a->y && y < a->y+a->height) {
            shape = a->cursor;
            break;
        }
    }
    SetCursor(LoadCursorW(NULL, MAKEINTRESOURCEW(ids[shape])));
}

static LRESULT CALLBACK dispatch(HWND, UINT, WPARAM, LPARAM, UINT_PTR, DWORD_PTR);
static LRESULT handle(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR id, wh_input *in)
{
    switch (msg) {
    case WM_NCDESTROY:
        RemoveWindowSubclass(hwnd, dispatch, id);
        in->hwnd = NULL;
        break;
    case WM_SETFOCUS: case WM_KILLFOCUS:
        stop_repeat(in);
        if (in->callbacks.focus) in->callbacks.focus(in->data, msg == WM_SETFOCUS);
        break;
    case WM_TIMER:
        if (wp != (WPARAM)&slot) break;
        if (in->held) {
            SetTimer(hwnd, (UINT_PTR)&slot, in->interval, NULL);
            PostMessageW(hwnd, in->held_system ? WM_SYSKEYDOWN : WM_KEYDOWN, in->held,
                         in->held_bits | (1L << 30) | OWN_REPEAT);
        }
        return 0;
    case WM_ENTERMENULOOP:
        stop_repeat(in);
        break;
    case WM_KEYDOWN: case WM_SYSKEYDOWN: case WM_KEYUP: case WM_SYSKEYUP:
        if (msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN) {
            if (repeat_filter(in, msg, wp, lp)) return 0;
        } else if (wp == in->held) {
            stop_repeat(in);
        }
        if (keyboard(in, wp, lp, msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN)) return 0;
        break;
    case WM_SETCURSOR:
        if (LOWORD(lp) == HTCLIENT) { cursor(in); return TRUE; }
        break;
    case WM_LBUTTONDOWN: case WM_LBUTTONUP: case WM_RBUTTONDOWN: case WM_RBUTTONUP:
    case WM_MBUTTONDOWN: case WM_MBUTTONUP: case WM_MOUSEMOVE: {
        if (!in->callbacks.pointer) break;
        if (msg == WM_MOUSEMOVE && !(wp & (MK_LBUTTON | MK_RBUTTON | MK_MBUTTON))) break;
        bool up = msg == WM_LBUTTONUP || msg == WM_RBUTTONUP || msg == WM_MBUTTONUP;
        wh_pointer_kind kind = msg == WM_MOUSEMOVE ? WH_POINTER_DRAG : up ? WH_POINTER_UP : WH_POINTER_DOWN;
        wh_pointer_button button = msg == WM_RBUTTONDOWN || msg == WM_RBUTTONUP ||
            (msg == WM_MOUSEMOVE && (wp & MK_RBUTTON)) ? WH_BUTTON_SECONDARY :
            msg == WM_MBUTTONDOWN || msg == WM_MBUTTONUP ||
            (msg == WM_MOUSEMOVE && (wp & MK_MBUTTON)) ? WH_BUTTON_MIDDLE : WH_BUTTON_PRIMARY;
        double s = scale(hwnd);
        const wh_pointer pointer = {kind, GET_X_LPARAM(lp)/s, GET_Y_LPARAM(lp)/s, modifiers(), 1, button};
        if (kind == WH_POINTER_DOWN) { stop_repeat(in); SetFocus(hwnd); SetCapture(hwnd); }
        if (up && !(wp & (MK_LBUTTON | MK_RBUTTON | MK_MBUTTON)) && GetCapture() == hwnd)
            ReleaseCapture();
        if (!in->disposed) in->callbacks.pointer(in->data, &pointer);
        return 0;
    }
    case WM_MOUSEWHEEL: case WM_MOUSEHWHEEL: {
        if (!in->callbacks.scroll) break;
        POINT p = {GET_X_LPARAM(lp), GET_Y_LPARAM(lp)};
        if (!ScreenToClient(hwnd, &p)) break;
        double s = scale(hwnd), lines = (double)GET_WHEEL_DELTA_WPARAM(wp) / WHEEL_DELTA;
        const wh_scroll event = {p.x/s, p.y/s, msg == WM_MOUSEHWHEEL ? -lines : 0,
                                 msg == WM_MOUSEWHEEL ? lines : 0, false, modifiers()};
        in->callbacks.scroll(in->data, &event);
        return 0;
    }
    }
    return DefSubclassProc(hwnd, msg, wp, lp);
}

static LRESULT CALLBACK dispatch(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR id, DWORD_PTR data)
{
    wh_input *in = (wh_input *)data;
    ++in->dispatch_depth;
    LRESULT result = handle(hwnd, msg, wp, lp, id, in);
    if (--in->dispatch_depth == 0 && in->disposed) free(in);
    return result;
}

static wh_result valid(const wh_input *in)
{
    if (!in) return WH_INVALID_ARGUMENT;
    if (in->thread != GetCurrentThreadId()) return WH_WRONG_THREAD;
    return in->hwnd ? WH_OK : WH_INVALID_STATE;
}

wh_result wh_input_create(wh_window *window, const wh_input_callbacks *cb, void *data, wh_input **out)
{
    if (!out) return WH_INVALID_ARGUMENT;
    *out = NULL;
    if (!window || !cb) return WH_INVALID_ARGUMENT;
    HWND hwnd = wh_win32_window(window);
    if (!hwnd) return WH_INVALID_STATE;
    DWORD_PTR previous;
    if (GetWindowSubclass(hwnd, dispatch, (UINT_PTR)&slot, &previous)) return WH_BUSY;
    wh_input *in = calloc(1, sizeof(*in));
    if (!in) return WH_OUT_OF_MEMORY;
    in->thread = GetCurrentThreadId();
    in->hwnd = hwnd;
    in->callbacks = *cb;
    in->data = data;
    if (!SetWindowSubclass(hwnd, dispatch, (UINT_PTR)&slot, (DWORD_PTR)in)) {
        free(in);
        return WH_PLATFORM_ERROR;
    }
    *out = in;
    return WH_OK;
}

wh_result wh_input_take_focus(wh_input *in)
{
    wh_result result = valid(in);
    if (result != WH_OK) return result;
    SetFocus(in->hwnd);
    return GetFocus() == in->hwnd ? WH_OK : WH_PLATFORM_ERROR;
}

wh_result wh_input_set_key_priority(wh_input *in, bool first)
{
    wh_result result = valid(in);
    if (result == WH_OK) in->first = first;
    return result;
}

wh_result wh_input_set_key_release(wh_input *in, wh_key_release release)
{
    wh_result result = valid(in);
    if (result == WH_OK) in->release = release;
    return result;
}

wh_result wh_input_set_key_repeat(wh_input *in, double delay, double interval)
{
    wh_result result = valid(in);
    if (result != WH_OK) return result;
    const bool off = delay == 0 && interval == 0;
    if (!off && !(isfinite(delay) && isfinite(interval) && delay >= 0.001 && delay <= 60 &&
                  interval >= 0.001 && interval <= 60))
        return WH_INVALID_ARGUMENT;
    stop_repeat(in);
    in->delay = (UINT)(delay * 1000 + 0.5);
    in->interval = (UINT)(interval * 1000 + 0.5);
    return WH_OK;
}

wh_result wh_input_set_cursor_areas(wh_input *in, const wh_cursor_area *areas, size_t count)
{
    wh_result result = valid(in);
    if (result != WH_OK) return result;
    if ((count && !areas) || count > SIZE_MAX / sizeof(*areas)) return WH_INVALID_ARGUMENT;
    for (size_t i = 0; i < count; ++i) {
        const wh_cursor_area *a = areas + i;
        if ((unsigned)a->cursor > WH_CURSOR_RESIZE_UP_DOWN || a->width < 0 || a->height < 0 ||
            !isfinite(a->x) || !isfinite(a->y) || !isfinite(a->width) || !isfinite(a->height))
            return WH_INVALID_ARGUMENT;
    }
    wh_cursor_area *copy = count ? malloc(count*sizeof(*copy)) : NULL;
    if (count && !copy) return WH_OUT_OF_MEMORY;
    if (count) memcpy(copy, areas, count*sizeof(*copy));
    free(in->areas);
    in->areas = copy;
    in->count = count;
    return WH_OK;
}

void wh_input_destroy(wh_input *in)
{
    if (!in || in->disposed || in->thread != GetCurrentThreadId()) return;
    stop_repeat(in);
    if (in->hwnd && !RemoveWindowSubclass(in->hwnd, dispatch, (UINT_PTR)&slot)) return;
    in->disposed = true;
    if (in->hwnd && GetCapture() == in->hwnd) ReleaseCapture();
    in->hwnd = NULL;
    free(in->areas);
    if (!in->dispatch_depth) free(in);
}
