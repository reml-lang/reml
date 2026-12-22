/* The Windows side of platform.h. It writes to the clipboard and puts one file in
 * the trash; the clipboard's text is put back. */
#include "platform.h"
#include "platform_win32.h"
#include "input_source.h"
#include "test_win32.h"

#include <commctrl.h>

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(test) do { if (!(test)) { fprintf(stderr, "%d: %s\n", __LINE__, #test); exit(1); } } while (0)

static char order[16];
static size_t placed;
static platform_timer *again;

static void mark_a(void *context) { (void)context; order[placed++] = 'a'; }
static void mark_b(void *context) { (void)context; order[placed++] = 'b'; }
static void mark_c(void *context) { (void)context; order[placed++] = 'c'; }
static void cancel_self(void *context)
{
    order[placed++] = 's';
    platform_cancel(context == &again ? again : NULL);
    again = NULL;
}

static void run_until_idle(void)
{
    for (int wait; (wait = platform_wait_ms()) >= 0;) {
        if (wait) Sleep((DWORD)wait);
        platform_run_due();
    }
}

static int heard;
static bool last_dark;
static void on_appearance(void *context, bool dark)
{
    (void)context;
    ++heard;
    last_dark = dark;
}

static bool stop = true;
static int asked;
static bool may_quit(void *context)
{
    (void)context;
    ++asked;
    return !stop;
}

static bool quit_posted(void)
{
    MSG message;
    return PeekMessageW(&message, NULL, WM_QUIT, WM_QUIT, PM_REMOVE) != 0;
}

/* Presses a button of the question on the screen, from another thread. */
static DWORD main_thread;
static volatile LONG pressed;

static BOOL CALLBACK find_dialog(HWND window, LPARAM id)
{
    wchar_t name[64];
    if (!IsWindowVisible(window) || !GetClassNameW(window, name, 64) || wcscmp(name, L"#32770")) return TRUE;
    PostMessageW(window, TDM_CLICK_BUTTON, (WPARAM)id, 0);
    pressed = 1;
    return FALSE;
}

static DWORD WINAPI press_button(void *button)
{
    for (int tries = 0; tries < 100 && !pressed; ++tries) {
        Sleep(50);
        EnumThreadWindows(main_thread, find_dialog, (LPARAM)button);
    }
    return 0;
}

int main(void)
{
    CHECK(platform_wait_ms() == -1);
    platform_timer *late = platform_after(0.12, mark_b, NULL), *never = platform_after(0.05, mark_c, NULL);
    platform_timer *soon = platform_after(0.02, mark_a, NULL);
    platform_enqueue(mark_c, NULL);
    CHECK(late && never && soon);
    platform_cancel(never);
    platform_cancel(NULL);
    CHECK(platform_wait_ms() == 0 && platform_run_due() == 1); /* The queue first. */
    run_until_idle();
    CHECK(!strcmp(order, "cab"));
    /* Fired timers stay until cancelled. */
    platform_cancel(soon);
    platform_cancel(late);
    CHECK(platform_wait_ms() == -1);
    placed = 0;
    again = platform_after(0, cancel_self, &again);
    CHECK(platform_run_due() == 1 && placed == 1 && !again && platform_wait_ms() == -1);

    /* The clipboard. */
    char *before = platform_clipboard_read();
    CHECK(platform_clipboard_write("日本語 and 😀 text"));
    char *back = platform_clipboard_read();
    CHECK(back && !strcmp(back, "日本語 and 😀 text"));
    free(back);
    if (before) {
        platform_clipboard_write(before);
        free(before);
    }

    /* Settings. */
    const char *domain = "ide-platform-test";
    char *missing = platform_setting_get(domain, "nothing");
    CHECK(!missing);
    CHECK(platform_setting_set(domain, "名前", "値 日本語") && platform_setting_set(domain, "plain", "on"));
    char *value = platform_setting_get(domain, "名前");
    CHECK(value && !strcmp(value, "値 日本語"));
    free(value);
    CHECK(platform_setting_set(domain, "plain", "off"));
    value = platform_setting_get(domain, "plain");
    CHECK(value && !strcmp(value, "off"));
    free(value);
    CHECK(RegDeleteTreeW(HKEY_CURRENT_USER, L"Software\\Reml\\ide-platform-test") == ERROR_SUCCESS);

    /* The trash. */
    char folder[PATH_MAX], path[PATH_MAX + 32];
    CHECK(test_folder(folder));
    snprintf(path, sizeof(path), "%s/ごみ.txt", folder);
    wchar_t *wide = win_wide(path);
    HANDLE made = CreateFileW(wide, GENERIC_WRITE, 0, NULL, CREATE_NEW, FILE_ATTRIBUTE_NORMAL, NULL);
    CHECK(made != INVALID_HANDLE_VALUE);
    CloseHandle(made);
    CHECK(GetFileAttributesW(wide) != INVALID_FILE_ATTRIBUTES);
    CHECK(platform_trash(path));
    CHECK(GetFileAttributesW(wide) == INVALID_FILE_ATTRIBUTES);
    CHECK(!platform_trash(path)); /* Nothing left to trash. */
    free(wide);
    test_remove_tree(folder);

    /* The look. */
    CHECK(!platform_set_appearance((platform_appearance)7));
    CHECK(platform_observe_appearance(on_appearance, NULL));
    const bool system = platform_is_dark();
    CHECK(platform_set_appearance(PLATFORM_APPEARANCE_DARK) && platform_is_dark());
    CHECK(system ? heard == 0 : heard == 1 && last_dark);
    heard = 0;
    CHECK(platform_set_appearance(PLATFORM_APPEARANCE_LIGHT) && !platform_is_dark() && heard == 1 && !last_dark);
    CHECK(platform_set_appearance(PLATFORM_APPEARANCE_LIGHT) && heard == 1); /* No change, no call. */
    CHECK(platform_set_appearance(PLATFORM_APPEARANCE_SYSTEM) && platform_is_dark() == system);
    platform_system_theme_changed();
    CHECK(platform_observe_appearance(NULL, NULL));
    platform_set_appearance(PLATFORM_APPEARANCE_DARK);
    CHECK(heard <= 3);
    platform_set_appearance(PLATFORM_APPEARANCE_SYSTEM);

    /* Quitting waits for the handler. */
    platform_quit(); /* No handler: quits. */
    CHECK(quit_posted());
    platform_set_quit_handler(may_quit, NULL);
    platform_quit();
    CHECK(asked == 1 && !quit_posted());
    stop = false;
    platform_quit();
    CHECK(asked == 2 && quit_posted());
    platform_set_quit_handler(NULL, NULL);
    platform_activate();

    /* A question with three buttons: the second is pressed from the side. */
    static const char *const choices[] = {"保存", "キャンセル", "保存しない"};
    main_thread = GetCurrentThreadId();
    HANDLE presser = CreateThread(NULL, 0, press_button, (void *)(INT_PTR)1001, 0, NULL);
    CHECK(presser);
    CHECK(platform_alert("「無題」の変更を保存しますか？", "保存しない場合、変更は失われます。", choices, 3) == 1);
    WaitForSingleObject(presser, 5000);
    CloseHandle(presser);
    CHECK(pressed);
    CHECK(platform_alert("x", "y", choices, 0) == -1 && platform_alert("x", "y", choices, 4) == -1);

    /* Without a focused window these do nothing. */
    input_source_use_ascii();
    input_source_restore();

    /* A PNG: 2 x 2, one pixel half transparent. */
    CHECK(test_folder(folder));
    snprintf(path, sizeof(path), "%s/画像.png", folder);
    const unsigned char pixels[2 * 8] = {255, 0, 0, 255, 0, 128, 0, 128, 0, 0, 255, 255, 10, 20, 30, 255};
    CHECK(platform_write_png(pixels, 2, 2, 8, path));
    wide = win_wide(path);
    HANDLE image = CreateFileW(wide, GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    CHECK(image != INVALID_HANDLE_VALUE);
    unsigned char head[32];
    DWORD got = 0;
    CHECK(ReadFile(image, head, sizeof(head), &got, NULL) && got == sizeof(head));
    CloseHandle(image);
    CHECK(!memcmp(head, "\x89PNG\r\n\x1a\n", 8) && !memcmp(head + 12, "IHDR", 4));
    CHECK(head[19] == 2 && head[23] == 2 && head[24] == 8 && head[25] == 6); /* 2 x 2, 8 bits, RGBA */
    free(wide);
    CHECK(!platform_write_png(pixels, 2, 2, 8, "C:/no such folder/x.png"));
    CHECK(!platform_write_png(pixels, 0, 2, 8, path));
    test_remove_tree(folder);
    puts("platform ok");
    return 0;
}
