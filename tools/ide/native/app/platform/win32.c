#include "platform.h"

#include "platform_win32.h"

#include <errno.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <wchar.h>
#include <windows.h>
#include <shellapi.h>
#include <commctrl.h>

/* Version 6 of the common controls, which TaskDialogIndirect is in. */
#pragma comment(linker, "/manifestdependency:\"type='win32' name='Microsoft.Windows.Common-Controls' version='6.0.0.0' processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'\"")

#define COBJMACROS
#include <wincodec.h>

/* ---- Timers and the queue. The application's own event loop calls
 * platform_wait_ms for how long it may sleep, and platform_run_due afterwards. */

struct platform_timer {
    struct platform_timer *next;
    uint64_t due;
    platform_callback callback;
    void *context;
    bool fired, once; /* once: the queue's entries, freed after they run. */
};

static struct platform_timer *timers, *last;

static struct platform_timer *add(double seconds, platform_callback callback, void *context, bool once)
{
    struct platform_timer *timer = calloc(1, sizeof(*timer));
    if (!timer) return NULL;
    const double wait = seconds > 0 ? seconds * 1000 : 0;
    timer->due = GetTickCount64() + (uint64_t)wait;
    timer->callback = callback;
    timer->context = context;
    timer->once = once;
    if (last) last->next = timer;
    else timers = timer;
    last = timer;
    return timer;
}

static void unlink_timer(struct platform_timer *timer)
{
    struct platform_timer *before = NULL;
    for (struct platform_timer *at = timers; at; before = at, at = at->next) {
        if (at != timer) continue;
        if (before) before->next = at->next;
        else timers = at->next;
        if (last == at) last = before;
        return;
    }
}

platform_timer *platform_after(double seconds, platform_callback callback, void *context)
{
    return add(seconds, callback, context, false);
}

void platform_cancel(platform_timer *timer)
{
    if (!timer) return;
    unlink_timer(timer);
    free(timer);
}

void platform_enqueue(platform_callback callback, void *context) { add(0, callback, context, true); }

/* ---- Watching child processes. Pipes cannot be waited on, so every watch is
 * asked again every few milliseconds while there are any. */

enum { WATCH_OUTPUT, WATCH_INPUT, WATCH_EXIT };
enum { WATCH_MS = 10 };

struct platform_watch {
    struct platform_watch *next;
    platform_callback callback;
    void *context;
    bool cancelled;
};

static struct platform_watch *watches;
static struct platform_timer *watch_timer;
static bool in_watch_round;

static void watch_round(void *context);

static void arm_watches(void)
{
    if (watches && !watch_timer) watch_timer = platform_after(WATCH_MS / 1000.0, watch_round, NULL);
}

static void sweep_watches(void)
{
    for (struct platform_watch **at = &watches; *at;) {
        struct platform_watch *one = *at;
        if (one->cancelled) {
            *at = one->next;
            free(one);
        } else {
            at = &one->next;
        }
    }
}

static void watch_round(void *context)
{
    (void)context;
    platform_cancel(watch_timer);
    watch_timer = NULL;
    in_watch_round = true;
    for (struct platform_watch *one = watches; one; one = one->next) {
        if (!one->cancelled) one->callback(one->context);
    }
    in_watch_round = false;
    sweep_watches();
    arm_watches();
}

static platform_watch *watch(platform_callback callback, void *context)
{
    struct platform_watch *one = calloc(1, sizeof(*one));
    if (!one) return NULL;
    one->callback = callback;
    one->context = context;
    /* At the end, so that one added from a callback waits for the next round. */
    struct platform_watch **at = &watches;
    while (*at) at = &(*at)->next;
    *at = one;
    arm_watches();
    return one;
}

platform_watch *platform_watch_output(pb_process *process, int stream, platform_callback callback, void *context)
{
    (void)process;
    (void)stream;
    return watch(callback, context);
}

platform_watch *platform_watch_input(pb_process *process, platform_callback callback, void *context)
{
    (void)process;
    return watch(callback, context);
}

platform_watch *platform_watch_exit(pb_process *process, platform_callback callback, void *context)
{
    (void)process;
    return watch(callback, context);
}

void platform_watch_cancel(platform_watch *one)
{
    if (!one) return;
    one->cancelled = true;
    if (!in_watch_round) sweep_watches();
}

int platform_wait_ms(void)
{
    uint64_t soonest = UINT64_MAX;
    for (const struct platform_timer *at = timers; at; at = at->next) {
        if (!at->fired && at->due < soonest) soonest = at->due;
    }
    if (soonest == UINT64_MAX) return -1;
    const uint64_t now = GetTickCount64();
    return soonest <= now ? 0 : (int)(soonest - now > 0x7fffffff ? 0x7fffffff : soonest - now);
}

size_t platform_run_due(void)
{
    size_t ran = 0;
    for (;;) {
        const uint64_t now = GetTickCount64();
        struct platform_timer *pick = NULL;
        for (struct platform_timer *at = timers; at; at = at->next) {
            if (!at->fired && at->due <= now && (!pick || at->due < pick->due)) pick = at;
        }
        if (!pick) return ran;
        const platform_callback callback = pick->callback;
        void *const context = pick->context;
        pick->fired = true;
        if (pick->once) {
            unlink_timer(pick);
            free(pick);
        }
        callback(context); /* May add or cancel timers, even this one. */
        ++ran;
    }
}

/* ---- The clipboard. */

bool platform_clipboard_write(const char *text)
{
    wchar_t *wide = win_wide(text);
    if (!wide) return false;
    const size_t bytes = (wcslen(wide) + 1) * sizeof(wchar_t);
    const HGLOBAL memory = GlobalAlloc(GMEM_MOVEABLE, bytes);
    bool done = false;
    if (memory) {
        void *locked = GlobalLock(memory);
        if (locked) {
            memcpy(locked, wide, bytes);
            GlobalUnlock(memory);
            if (OpenClipboard(NULL)) {
                done = EmptyClipboard() && SetClipboardData(CF_UNICODETEXT, memory);
                CloseClipboard();
            }
        }
        if (!done) GlobalFree(memory); /* The clipboard owns it after a successful set. */
    }
    free(wide);
    return done;
}

char *platform_clipboard_read(void)
{
    if (!IsClipboardFormatAvailable(CF_UNICODETEXT) || !OpenClipboard(NULL)) return NULL;
    char *text = NULL;
    const HANDLE data = GetClipboardData(CF_UNICODETEXT);
    const wchar_t *wide = data ? GlobalLock(data) : NULL;
    if (wide) {
        text = win_utf8(wide); /* Separators are not for paths here. */
        GlobalUnlock(data);
    }
    CloseClipboard();
    if (!text) return NULL;
    return text;
}

/* ---- The file manager and the trash. */

static wchar_t *native_path(const char *path)
{
    wchar_t *wide = win_wide(path);
    for (wchar_t *at = wide; at && *at; ++at) {
        if (*at == L'/') *at = L'\\';
    }
    return wide;
}

bool platform_reveal(const char *const *paths, size_t count)
{
    bool shown = count > 0;
    for (size_t i = 0; i < count; ++i) {
        wchar_t *wide = native_path(paths[i]);
        if (!wide) { shown = false; continue; }
        const size_t size = wcslen(wide) + 16;
        wchar_t *arguments = malloc(size * sizeof(*arguments));
        if (arguments) {
            swprintf(arguments, size, L"/select,\"%ls\"", wide);
            shown &= (INT_PTR)ShellExecuteW(NULL, L"open", L"explorer.exe", arguments, NULL, SW_SHOWNORMAL) > 32;
        } else {
            shown = false;
        }
        free(arguments);
        free(wide);
    }
    return shown;
}

bool platform_trash(const char *path)
{
    wchar_t *wide = native_path(path);
    if (!wide) return false;
    const size_t length = wcslen(wide);
    wchar_t *list = calloc(length + 2, sizeof(*list)); /* Ends with two NULs. */
    if (!list) {
        free(wide);
        return false;
    }
    memcpy(list, wide, length * sizeof(*list));
    SHFILEOPSTRUCTW operation = {0};
    operation.wFunc = FO_DELETE;
    operation.pFrom = list;
    operation.fFlags = FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT;
    const bool done = SHFileOperationW(&operation) == 0 && !operation.fAnyOperationsAborted;
    free(list);
    free(wide);
    return done;
}

/* ---- Settings, as values under HKEY_CURRENT_USER\Software\Reml\<domain>. */

static wchar_t *settings_key(const char *domain)
{
    wchar_t *name = win_wide(domain);
    if (!name) return NULL;
    const size_t size = wcslen(name) + 16;
    wchar_t *key = malloc(size * sizeof(*key));
    if (key) swprintf(key, size, L"Software\\Reml\\%ls", name);
    free(name);
    return key;
}

char *platform_setting_get(const char *domain, const char *key)
{
    wchar_t *path = settings_key(domain), *name = win_wide(key);
    char *result = NULL;
    HKEY handle;
    if (path && name && RegOpenKeyExW(HKEY_CURRENT_USER, path, 0, KEY_QUERY_VALUE, &handle) == ERROR_SUCCESS) {
        DWORD type, bytes = 0;
        if (RegQueryValueExW(handle, name, NULL, &type, NULL, &bytes) == ERROR_SUCCESS && type == REG_SZ) {
            wchar_t *value = calloc(bytes / sizeof(wchar_t) + 1, sizeof(wchar_t));
            if (value && RegQueryValueExW(handle, name, NULL, &type, (BYTE *)value, &bytes) == ERROR_SUCCESS) {
                result = win_utf8(value);
            }
            free(value);
        }
        RegCloseKey(handle);
    }
    free(path);
    free(name);
    return result;
}

bool platform_setting_set(const char *domain, const char *key, const char *value)
{
    wchar_t *path = settings_key(domain), *name = win_wide(key), *text = win_wide(value);
    bool saved = false;
    HKEY handle;
    if (path && name && text &&
        RegCreateKeyExW(HKEY_CURRENT_USER, path, 0, NULL, 0, KEY_SET_VALUE, NULL, &handle, NULL) == ERROR_SUCCESS) {
        saved = RegSetValueExW(handle, name, 0, REG_SZ, (const BYTE *)text,
                               (DWORD)((wcslen(text) + 1) * sizeof(wchar_t))) == ERROR_SUCCESS;
        RegCloseKey(handle);
    }
    free(path);
    free(name);
    free(text);
    return saved;
}

/* ---- Questions. TaskDialogIndirect is only in version 6 of the common controls,
 * which a program gets by carrying a manifest that asks for it. Without one the
 * function is not found, and platform_alert returns -1. */

typedef HRESULT(WINAPI *task_dialog)(const TASKDIALOGCONFIG *, int *, int *, BOOL *);

long platform_alert(const char *title, const char *detail, const char *const *buttons, size_t count)
{
    if (count < 1 || count > 3) return -1;
    wchar_t *heading = win_wide(title), *body = win_wide(detail);
    wchar_t *labels[3] = {0};
    TASKDIALOG_BUTTON choices[3];
    bool ok = heading && body;
    for (size_t i = 0; ok && i < count; ++i) {
        labels[i] = win_wide(buttons[i]);
        ok = labels[i] != NULL;
        choices[i] = (TASKDIALOG_BUTTON){(int)(1000 + i), labels[i]};
    }
    long chosen = -1;
    if (ok) {
        TASKDIALOGCONFIG config = {sizeof(config)};
        config.dwFlags = TDF_ALLOW_DIALOG_CANCELLATION;
        config.pszMainInstruction = heading;
        config.pszContent = body;
        config.pButtons = choices;
        config.cButtons = (UINT)count;
        config.nDefaultButton = 1000;
        config.pszMainIcon = TD_WARNING_ICON;
        int pressed = 0;
        const HMODULE controls = LoadLibraryW(L"comctl32.dll");
        const task_dialog show = controls ? (task_dialog)(void *)GetProcAddress(controls, "TaskDialogIndirect") : NULL;
        if (show && SUCCEEDED(show(&config, &pressed, NULL, NULL))) {
            chosen = pressed >= 1000 && pressed < 1000 + (int)count ? pressed - 1000 : (long)count - 1;
        }
    }
    free(heading);
    free(body);
    for (size_t i = 0; i < 3; ++i) free(labels[i]);
    return chosen;
}

/* ---- The look. The system's choice is the "apps use light theme" value. */

static platform_appearance chosen = PLATFORM_APPEARANCE_SYSTEM;
static void (*observer)(void *context, bool dark);
static void *observer_context;
static bool reported; /* What the observer last was told, or the state at the start. */

static bool system_dark(void)
{
    DWORD light = 1, size = sizeof(light);
    RegGetValueW(HKEY_CURRENT_USER, L"Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize",
                 L"AppsUseLightTheme", RRF_RT_REG_DWORD, NULL, &light, &size);
    return light == 0;
}

bool platform_is_dark(void)
{
    return chosen == PLATFORM_APPEARANCE_DARK || (chosen == PLATFORM_APPEARANCE_SYSTEM && system_dark());
}

static void tell(void)
{
    const bool dark = platform_is_dark();
    if (dark == reported) return;
    reported = dark;
    if (observer) observer(observer_context, dark);
}

bool platform_set_appearance(platform_appearance appearance)
{
    if ((int)appearance < PLATFORM_APPEARANCE_SYSTEM || appearance > PLATFORM_APPEARANCE_DARK) return false;
    chosen = appearance;
    tell();
    return true;
}

bool platform_observe_appearance(void (*changed)(void *context, bool dark), void *context)
{
    observer = changed;
    observer_context = context;
    reported = platform_is_dark();
    return true;
}

void platform_system_theme_changed(void) { tell(); }

/* ---- Quitting. */

static bool (*quit_handler)(void *context);
static void *quit_context;

void platform_set_quit_handler(bool (*may_quit)(void *context), void *context)
{
    quit_handler = may_quit;
    quit_context = context;
}

void platform_quit(void)
{
    if (!quit_handler || quit_handler(quit_context)) PostQuitMessage(0);
}

/* The window decides its own activation (wh_window_request_focus). */
void platform_activate(void) {}

/* ---- PNG files through the Windows Imaging Component. */

bool platform_write_png(const unsigned char *rgba, int width, int height, size_t stride, const char *path)
{
    if (width <= 0 || height <= 0 || stride < (size_t)width * 4) return false;
    const size_t row = (size_t)width * 4;
    unsigned char *bgra = malloc(row * (size_t)height);
    wchar_t *name = native_path(path);
    if (!bgra || !name) {
        free(bgra);
        free(name);
        return false;
    }
    for (int y = 0; y < height; ++y) { /* Straight alpha, in the order WIC names BGRA. */
        const unsigned char *from = rgba + stride * (size_t)y;
        unsigned char *to = bgra + row * (size_t)y;
        for (int x = 0; x < width; ++x, from += 4, to += 4) {
            const unsigned alpha = from[3];
            for (int c = 0; c < 3; ++c) {
                const unsigned value = alpha ? (from[c] * 255u + alpha / 2) / alpha : 0;
                to[2 - c] = (unsigned char)(value > 255 ? 255 : value);
            }
            to[3] = (unsigned char)alpha;
        }
    }
    const HRESULT started = CoInitializeEx(NULL, COINIT_APARTMENTTHREADED);
    IWICImagingFactory *factory = NULL;
    IWICStream *stream = NULL;
    IWICBitmapEncoder *encoder = NULL;
    IWICBitmapFrameEncode *frame = NULL;
    IPropertyBag2 *options = NULL;
    WICPixelFormatGUID format = GUID_WICPixelFormat32bppBGRA;
    bool written = SUCCEEDED(CoCreateInstance(&CLSID_WICImagingFactory, NULL, CLSCTX_INPROC_SERVER,
                                              &IID_IWICImagingFactory, (void **)&factory)) &&
        SUCCEEDED(IWICImagingFactory_CreateStream(factory, &stream)) &&
        SUCCEEDED(IWICStream_InitializeFromFilename(stream, name, GENERIC_WRITE)) &&
        SUCCEEDED(IWICImagingFactory_CreateEncoder(factory, &GUID_ContainerFormatPng, NULL, &encoder)) &&
        SUCCEEDED(IWICBitmapEncoder_Initialize(encoder, (IStream *)stream, WICBitmapEncoderNoCache)) &&
        SUCCEEDED(IWICBitmapEncoder_CreateNewFrame(encoder, &frame, &options)) &&
        SUCCEEDED(IWICBitmapFrameEncode_Initialize(frame, options)) &&
        SUCCEEDED(IWICBitmapFrameEncode_SetSize(frame, (UINT)width, (UINT)height)) &&
        SUCCEEDED(IWICBitmapFrameEncode_SetPixelFormat(frame, &format)) &&
        IsEqualGUID(&format, &GUID_WICPixelFormat32bppBGRA) &&
        SUCCEEDED(IWICBitmapFrameEncode_WritePixels(frame, (UINT)height, (UINT)row, (UINT)(row * (size_t)height), bgra)) &&
        SUCCEEDED(IWICBitmapFrameEncode_Commit(frame)) && SUCCEEDED(IWICBitmapEncoder_Commit(encoder));
    if (written) written = SUCCEEDED(IWICStream_Commit(stream, STGC_DEFAULT));
    if (options) IPropertyBag2_Release(options);
    if (frame) IWICBitmapFrameEncode_Release(frame);
    if (encoder) IWICBitmapEncoder_Release(encoder);
    if (stream) IWICStream_Release(stream);
    if (factory) IWICImagingFactory_Release(factory);
    if (SUCCEEDED(started)) CoUninitialize();
    free(bgra);
    if (!written) DeleteFileW(name);
    free(name);
    return written;
}
