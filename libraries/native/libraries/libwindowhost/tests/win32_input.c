#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <windowhost/input.h>
#include <windowhost/win32.h>
#include <stdio.h>
#include <stdlib.h>
#include <math.h>
#define CHECK(x) do { if (!(x)) { fprintf(stderr,"%d: %s\n",__LINE__,#x); exit(1); } } while (0)

typedef struct {
    unsigned down, up, commands, pointers, wheel;
    double scale;
} log_state;
static void pump(DWORD milliseconds)
{
    const ULONGLONG end = GetTickCount64() + milliseconds;
    while (GetTickCount64() < end) {
        MSG message;
        while (PeekMessageW(&message, NULL, 0, 0, PM_REMOVE)) DispatchMessageW(&message);
        Sleep(5);
    }
}
static bool key(void *data, const wh_key *k)
{
    log_state *log = data;
    CHECK(k->native_code == VK_RIGHT && k->repeat == (log->down >= 1));
    log->down++;
    return true;
}
static bool command(void *data, wh_command c, bool extend)
{
    CHECK(c == WH_COMMAND_MOVE_RIGHT && !extend);
    ++((log_state *)data)->commands;
    return true;
}
static void release(void *data, const wh_key *k)
{
    CHECK(k->native_code == VK_RIGHT && !k->repeat);
    ++((log_state *)data)->up;
}
static void pointer(void *data, const wh_pointer *p)
{
    log_state *log = data;
    CHECK(p->button == WH_BUTTON_SECONDARY && (unsigned)p->kind == log->pointers);
    CHECK(fabs(p->x*log->scale-12) < .01 && fabs(p->y*log->scale-8) < .01);
    log->pointers++;
}
static void scroll(void *data, const wh_scroll *s)
{
    CHECK(s->delta_y == 1 && s->delta_x == 0 && !s->precise);
    ++((log_state *)data)->wheel;
}
int main(void)
{
    CHECK(SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2));
    CHECK(wh_win32_initialize() == WH_OK);
    wh_context *ctx;
    wh_window *window;
    const wh_window_options options = {"Windows input",320,180,NULL,NULL,NULL};
    CHECK(wh_context_create(&ctx) == WH_OK);
    CHECK(wh_window_create(ctx, &options, &window) == WH_OK);
    CHECK(wh_window_set_shown(window,true) == WH_OK);
    HWND hwnd = wh_win32_window(window);
    wh_input *in, *duplicate;
    const wh_input_callbacks callbacks = {key, command, pointer, scroll, NULL};
    log_state log = {.scale = GetDpiForWindow(hwnd)/96.0};
    CHECK(wh_input_create(window,&callbacks,&log,&in) == WH_OK);
    CHECK(wh_input_create(window,&callbacks,&log,&duplicate) == WH_BUSY && !duplicate);
    CHECK(wh_input_set_key_release(in,release) == WH_OK);
    CHECK(wh_input_take_focus(in) == WH_OK);
    CHECK(wh_input_set_key_repeat(in,0,0) == WH_OK);
    CHECK(wh_input_set_key_repeat(in,0.3,0) == WH_INVALID_ARGUMENT);
    CHECK(wh_input_set_key_repeat(in,0.3,0.1) == WH_OK);
    CHECK(wh_input_set_key_repeat(in,0,0) == WH_OK);
    CHECK(wh_input_set_cursor_areas(in,NULL,1) == WH_INVALID_ARGUMENT);
    SendMessageW(hwnd,WM_KEYDOWN,VK_RIGHT,1);
    SendMessageW(hwnd,WM_KEYUP,VK_RIGHT,0);
    CHECK(log.commands == 1 && log.down == 0 && log.up == 1);
    CHECK(wh_input_set_key_priority(in,true) == WH_OK);
    SendMessageW(hwnd,WM_KEYDOWN,VK_RIGHT,1);
    SendMessageW(hwnd,WM_KEYDOWN,VK_RIGHT,1L<<30);
    SendMessageW(hwnd,WM_KEYUP,VK_RIGHT,0);
    CHECK(log.commands == 1 && log.down == 2 && log.up == 2);
    SendMessageW(hwnd,WM_RBUTTONDOWN,MK_RBUTTON,MAKELPARAM(12,8));
    SendMessageW(hwnd,WM_MOUSEMOVE,MK_RBUTTON,MAKELPARAM(12,8));
    SendMessageW(hwnd,WM_RBUTTONUP,0,MAKELPARAM(12,8));
    SendMessageW(hwnd,WM_MOUSEWHEEL,MAKEWPARAM(0,WHEEL_DELTA),0);
    CHECK(log.pointers == 3 && log.wheel == 1 && GetCapture() != hwnd);
    /* With its own times the system's repetitions are dropped, and the library
     * repeats after the delay until the key is released. */
    CHECK(wh_input_set_key_repeat(in,0.05,0.02) == WH_OK);
    log.down = 0;
    log.up = 0;
    SendMessageW(hwnd,WM_KEYDOWN,VK_RIGHT,1);
    SendMessageW(hwnd,WM_KEYDOWN,VK_RIGHT,1L<<30);
    CHECK(log.down == 1);
    pump(200);
    CHECK(log.down >= 3);
    SendMessageW(hwnd,WM_KEYUP,VK_RIGHT,0);
    pump(30); /* One may already have been posted. */
    const unsigned stopped = log.down;
    pump(100);
    CHECK(log.down == stopped && log.up == 1);
    wh_input_destroy(in);
    log.down = 2;
    SendMessageW(hwnd,WM_KEYDOWN,VK_RIGHT,1);
    CHECK(log.down == 2);
    CHECK(wh_window_destroy(window) == WH_OK);
    CHECK(wh_context_destroy(ctx) == WH_OK);
    return 0;
}
