/* The settings window: ordinary controls in a window of its own. A change takes
 * effect at once, as the controls are read whenever one is used. */
#include "app.h"

#include <textlayout/textlayout.h>

#include <commctrl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum { ID_FIRST = 100, ID_MODE = ID_FIRST, ID_THEME, ID_FACE, ID_MONO, ID_STANDARD, ID_SIZE, ID_HEIGHT,
       ID_LIGATURES, ID_HIGHLIGHT, ID_NUMBERS, ID_AUTO_INDENT, ID_INDENT, ID_ANALYSIS, ID_KEYMAP, ID_VIM_IME,
       ID_VIM_CLIPBOARD, ID_VIM_ESCAPE, ID_EMACS_CLIPBOARD, ID_EMACS_ALT, ID_EMACS_ESCAPE, ID_REML,
       ID_FRONTEND, ID_REPEAT, ID_DELAY, ID_INTERVAL, ID_END };

static const int HEIGHTS[] = {120, 140, 150, 160, 180, 200};
static const int INDENTS[] = {1, 2, 3, 4, 5, 6, 7, 8};
static const int DELAYS[] = {150, 200, 250, 300, 400, 500, 700, 1000};
static const int INTERVALS[] = {15, 20, 30, 40, 50, 80, 100, 150};

static struct {
    app_state *app;
    HFONT font;
    double scale;
    bool filling; /* The controls are being set, not used. */
    char **mono, **standard;
    size_t mono_count, standard_count;
} ui;

/* Tab moves between the controls and Escape closes, as in a dialog. */
static LRESULT CALLBACK keys_of_dialog(HWND window, UINT message, WPARAM wparam, LPARAM lparam, UINT_PTR id,
                                       DWORD_PTR data)
{
    (void)data;
    const HWND parent = GetParent(window);
    if (message == WM_KEYDOWN && wparam == VK_TAB) {
        const HWND next = GetNextDlgTabItem(parent, window, GetKeyState(VK_SHIFT) < 0);
        if (next) SetFocus(next);
        return 0;
    }
    if (message == WM_KEYDOWN && wparam == VK_ESCAPE && !SendMessageW(window, CB_GETDROPPEDSTATE, 0, 0)) {
        PostMessageW(parent, WM_CLOSE, 0, 0);
        return 0;
    }
    if (message == WM_CHAR && (wparam == '\t' || wparam == 27)) return 0;
    if (message == WM_NCDESTROY) RemoveWindowSubclass(window, keys_of_dialog, id);
    return DefSubclassProc(window, message, wparam, lparam);
}

static HWND control(HWND parent, const wchar_t *class_name, const char *text, DWORD style, int id, double x, double y,
                    double width, double height)
{
    wchar_t *wide = win_wide(text);
    HWND made = CreateWindowExW(!wcscmp(class_name, L"EDIT") ? WS_EX_CLIENTEDGE : 0, class_name, wide ? wide : L"",
                                WS_CHILD | WS_VISIBLE | style, (int)(x * ui.scale), (int)(y * ui.scale),
                                (int)(width * ui.scale), (int)(height * ui.scale), parent, (HMENU)(INT_PTR)id,
                                GetModuleHandleW(NULL), NULL);
    free(wide);
    if (made) SendMessageW(made, WM_SETFONT, (WPARAM)ui.font, TRUE);
    if (made && (style & WS_TABSTOP)) SetWindowSubclass(made, keys_of_dialog, 1, 0);
    return made;
}

/* Where the right column's leftmost controls start. */
enum { RIGHT_COLUMN = 390 };

static void heading(HWND window, const char *text, double x, double y)
{
    control(window, L"STATIC", text, 0, 0, x, y, 300, 20);
}

static HWND combo(HWND window, const char *label, int id, double x, double y)
{
    control(window, L"STATIC", label, SS_RIGHT, 0, x, y + 4, 110, 20);
    return control(window, L"COMBOBOX", "", CBS_DROPDOWNLIST | WS_VSCROLL | WS_TABSTOP, id, x + 118, y, 210, 300);
}

/* A check box paints its whole rectangle again when the pointer is over it or
 * it changes, so one of the left column must end before the right one begins. */
static void check(HWND window, const char *label, int id, double x, double y)
{
    const double width = x < RIGHT_COLUMN ? RIGHT_COLUMN - x : 360;
    control(window, L"BUTTON", label, BS_AUTOCHECKBOX | WS_TABSTOP, id, x, y, width, 22);
}

static void put(HWND window, int id, const char *text)
{
    wchar_t *wide = win_wide(text);
    if (wide) SendDlgItemMessageW(window, id, CB_ADDSTRING, 0, (LPARAM)wide);
    free(wide);
}

static void choose(HWND window, int id, int index) { SendDlgItemMessageW(window, id, CB_SETCURSEL, (WPARAM)index, 0); }
static int chosen(HWND window, int id) { return (int)SendDlgItemMessageW(window, id, CB_GETCURSEL, 0, 0); }
static void set_check(HWND window, int id, bool on) { CheckDlgButton(window, id, on ? BST_CHECKED : BST_UNCHECKED); }
static bool checked(HWND window, int id) { return IsDlgButtonChecked(window, id) == BST_CHECKED; }

/* The system's font first, then the installed families. */
static void fonts(HWND window, int id, char **families, size_t count, const char *current)
{
    SendDlgItemMessageW(window, id, CB_RESETCONTENT, 0, 0);
    put(window, id, "システム（既定）");
    int selected = 0;
    for (size_t i = 0; i < count; ++i) {
        put(window, id, families[i]);
        if (!strcmp(families[i], current)) selected = (int)i + 1;
    }
    if (*current && !selected) { /* A font that is no longer installed stays chosen. */
        put(window, id, current);
        selected = (int)count + 1;
    }
    choose(window, id, selected);
}

/* Numbers, with the stored one added when it is not listed. */
static void numbers(HWND window, int id, const int *values, size_t count, int current, const char *format,
                    double scale)
{
    SendDlgItemMessageW(window, id, CB_RESETCONTENT, 0, 0);
    int selected = 0, at = 0;
    bool placed = false;
    for (size_t i = 0; i <= count; ++i) {
        const bool here = !placed && (i == count || values[i] >= current);
        const bool own = here && (i == count || values[i] != current);
        for (int k = own ? 0 : 1; k < 2; ++k) {
            if (k == 1 && i == count) break;
            const int value = k == 0 ? current : values[i];
            char title[32];
            snprintf(title, sizeof(title), format, value / scale);
            put(window, id, title);
            SendDlgItemMessageW(window, id, CB_SETITEMDATA, (WPARAM)at, value);
            ++at;
        }
        if (here) {
            selected = own ? at - (i == count ? 1 : 2) : at - 1;
            placed = true;
        }
    }
    choose(window, id, selected);
}

static int number(HWND window, int id, int fallback)
{
    const int index = chosen(window, id);
    if (index < 0) return fallback;
    return (int)SendDlgItemMessageW(window, id, CB_GETITEMDATA, (WPARAM)index, 0);
}

static void enable_dependents(HWND window, int keymap)
{
    for (int id = ID_VIM_IME; id <= ID_VIM_ESCAPE; ++id) EnableWindow(GetDlgItem(window, id), keymap == KEYMAP_VIM);
    for (int id = ID_EMACS_CLIPBOARD; id <= ID_EMACS_ESCAPE; ++id)
        EnableWindow(GetDlgItem(window, id), keymap == KEYMAP_EMACS);
}

static void fill(HWND window)
{
    const ide_settings *s = &ui.app->settings;
    ui.filling = true;
    choose(window, ID_MODE, (int)s->mode);
    choose(window, ID_THEME, s->theme);
    choose(window, ID_FACE, s->proportional);
    fonts(window, ID_MONO, ui.mono, ui.mono_count, s->mono_font);
    fonts(window, ID_STANDARD, ui.standard, ui.standard_count, s->standard_font);
    size_t sizes = 0;
    const int *size = settings_font_sizes(&sizes);
    numbers(window, ID_SIZE, size, sizes, s->font_size, "%.0f pt", 1);
    numbers(window, ID_HEIGHT, HEIGHTS, sizeof(HEIGHTS) / sizeof(*HEIGHTS), s->line_percent, "%.1f 倍", 100);
    numbers(window, ID_INDENT, INDENTS, sizeof(INDENTS) / sizeof(*INDENTS), s->indent_width, "%.0f 個", 1);
    set_check(window, ID_LIGATURES, s->ligatures);
    set_check(window, ID_HIGHLIGHT, s->highlight);
    set_check(window, ID_NUMBERS, s->line_numbers);
    set_check(window, ID_AUTO_INDENT, s->auto_indent);
    set_check(window, ID_ANALYSIS, s->analysis);
    choose(window, ID_REPEAT, s->own_repeat);
    numbers(window, ID_DELAY, DELAYS, sizeof(DELAYS) / sizeof(*DELAYS), s->repeat_delay, "%.0f ms", 1);
    numbers(window, ID_INTERVAL, INTERVALS, sizeof(INTERVALS) / sizeof(*INTERVALS), s->repeat_interval, "%.0f ms", 1);
    EnableWindow(GetDlgItem(window, ID_DELAY), s->own_repeat);
    EnableWindow(GetDlgItem(window, ID_INTERVAL), s->own_repeat);
    choose(window, ID_KEYMAP, s->keymap);
    set_check(window, ID_VIM_IME, s->vim_ime);
    set_check(window, ID_VIM_CLIPBOARD, s->vim_clipboard);
    choose(window, ID_VIM_ESCAPE, s->vim_escape);
    set_check(window, ID_EMACS_CLIPBOARD, s->emacs_clipboard);
    set_check(window, ID_EMACS_ALT, s->emacs_option_meta);
    set_check(window, ID_EMACS_ESCAPE, s->emacs_escape_meta);
    wchar_t *reml = win_wide(s->reml_path), *frontend = win_wide(s->frontend_path);
    if (reml) SetDlgItemTextW(window, ID_REML, reml);
    if (frontend) SetDlgItemTextW(window, ID_FRONTEND, frontend);
    free(reml);
    free(frontend);
    enable_dependents(window, s->keymap);
    ui.filling = false;
}

static void family(HWND window, int id, char *out)
{
    const int index = chosen(window, id);
    if (index == 0) out[0] = '\0';
    if (index <= 0) return;
    wchar_t wide[FONT_NAME_LIMIT];
    if (SendDlgItemMessageW(window, id, CB_GETLBTEXTLEN, (WPARAM)index, 0) >= FONT_NAME_LIMIT) return;
    SendDlgItemMessageW(window, id, CB_GETLBTEXT, (WPARAM)index, (LPARAM)wide);
    char *name = win_utf8(wide);
    if (name) snprintf(out, FONT_NAME_LIMIT, "%s", name);
    free(name);
}

static void tool_path(HWND window, int id, char *out)
{
    wchar_t wide[TOOL_PATH_LIMIT];
    GetDlgItemTextW(window, id, wide, TOOL_PATH_LIMIT);
    char *text = win_utf8(wide);
    if (!text) return;
    /* Blanks and quotes around a pasted path are not part of it. */
    char *at = text;
    while (*at == ' ' || *at == '"') ++at;
    size_t n = strlen(at);
    while (n && (at[n - 1] == ' ' || at[n - 1] == '"')) at[--n] = '\0';
    if (n < TOOL_PATH_LIMIT) memcpy(out, at, n + 1);
    free(text);
}

static void take(HWND window)
{
    ide_settings s = ui.app->settings;
    s.mode = (ide_mode)chosen(window, ID_MODE);
    s.theme = chosen(window, ID_THEME);
    s.proportional = chosen(window, ID_FACE) == 1;
    family(window, ID_MONO, s.mono_font);
    family(window, ID_STANDARD, s.standard_font);
    s.font_size = number(window, ID_SIZE, s.font_size);
    s.line_percent = number(window, ID_HEIGHT, s.line_percent);
    s.indent_width = number(window, ID_INDENT, s.indent_width);
    s.ligatures = checked(window, ID_LIGATURES);
    s.highlight = checked(window, ID_HIGHLIGHT);
    s.line_numbers = checked(window, ID_NUMBERS);
    s.auto_indent = checked(window, ID_AUTO_INDENT);
    s.analysis = checked(window, ID_ANALYSIS);
    s.own_repeat = chosen(window, ID_REPEAT) == 1;
    s.repeat_delay = number(window, ID_DELAY, s.repeat_delay);
    s.repeat_interval = number(window, ID_INTERVAL, s.repeat_interval);
    EnableWindow(GetDlgItem(window, ID_DELAY), s.own_repeat);
    EnableWindow(GetDlgItem(window, ID_INTERVAL), s.own_repeat);
    s.keymap = chosen(window, ID_KEYMAP);
    s.vim_ime = checked(window, ID_VIM_IME);
    s.vim_clipboard = checked(window, ID_VIM_CLIPBOARD);
    s.vim_escape = chosen(window, ID_VIM_ESCAPE);
    s.emacs_clipboard = checked(window, ID_EMACS_CLIPBOARD);
    s.emacs_option_meta = checked(window, ID_EMACS_ALT);
    s.emacs_escape_meta = checked(window, ID_EMACS_ESCAPE);
    tool_path(window, ID_REML, s.reml_path);
    tool_path(window, ID_FRONTEND, s.frontend_path);
    enable_dependents(window, s.keymap);
    apply_settings(ui.app, s);
}

static LRESULT CALLBACK procedure(HWND window, UINT message, WPARAM wparam, LPARAM lparam)
{
    LRESULT colored;
    if (dark_settings_message(window, message, wparam, lparam, &colored)) return colored;
    if (message == WM_COMMAND && !ui.filling) {
        const int id = LOWORD(wparam), code = HIWORD(wparam);
        const bool edit = id == ID_REML || id == ID_FRONTEND;
        if (id >= ID_FIRST && id < ID_END && (edit ? code == EN_KILLFOCUS : code == CBN_SELCHANGE || code == BN_CLICKED))
            take(window);
        return 0;
    }
    if (message == WM_CLOSE) {
        take(window); /* A path still being typed. */
        DestroyWindow(window);
        return 0;
    }
    if (message == WM_DESTROY) {
        ui.app->preferences = NULL;
        DeleteObject(ui.font);
        tl_families_free(ui.mono, ui.mono_count);
        tl_families_free(ui.standard, ui.standard_count);
        ui.mono = ui.standard = NULL;
        return 0;
    }
    return DefWindowProcW(window, message, wparam, lparam);
}

void settings_refresh(app_state *app)
{
    if (app->preferences) fill(app->preferences);
}

void settings_show(app_state *app)
{
    if (app->preferences) {
        SetForegroundWindow(app->preferences);
        return;
    }
    static bool registered;
    if (!registered) {
        const WNDCLASSW class_of = {.lpfnWndProc = procedure, .hInstance = GetModuleHandleW(NULL),
                                    .hCursor = LoadCursorW(NULL, MAKEINTRESOURCEW(32512)),
                                    .hbrBackground = (HBRUSH)(COLOR_3DFACE + 1), .lpszClassName = L"RemlIdeSettings"};
        if (!RegisterClassW(&class_of)) return;
        registered = true;
    }
    ui.app = app;
    HWND owner = wh_win32_window(app->window);
    const UINT dpi = GetDpiForWindow(owner);
    ui.scale = dpi / 96.0;
    NONCLIENTMETRICSW metrics = {.cbSize = sizeof(metrics)};
    SystemParametersInfoForDpi(SPI_GETNONCLIENTMETRICS, sizeof(metrics), &metrics, 0, dpi);
    ui.font = CreateFontIndirectW(&metrics.lfMessageFont);
    RECT area = {0, 0, (LONG)(780 * ui.scale), (LONG)(570 * ui.scale)};
    const DWORD style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU;
    AdjustWindowRectExForDpi(&area, style, FALSE, 0, dpi);
    HWND window = CreateWindowExW(0, L"RemlIdeSettings", L"設定", style, CW_USEDEFAULT, CW_USEDEFAULT,
                                  area.right - area.left, area.bottom - area.top, owner, NULL,
                                  GetModuleHandleW(NULL), NULL);
    if (!window) return;
    ui.mono = tl_families(true, &ui.mono_count);
    ui.standard = tl_families(false, &ui.standard_count);
    ui.filling = true;

    double y = 12;
    heading(window, "外観", 12, y);
    combo(window, "外観モード:", ID_MODE, 12, y += 24);
    combo(window, "テーマ:", ID_THEME, 12, y += 30);
    combo(window, "本文のフォント:", ID_FACE, 12, y += 30);
    combo(window, "等幅フォント:", ID_MONO, 12, y += 30);
    combo(window, "標準フォント:", ID_STANDARD, 12, y += 30);
    combo(window, "文字サイズ:", ID_SIZE, 12, y += 30);
    combo(window, "行の高さ:", ID_HEIGHT, 12, y += 30);
    check(window, "合字（リガチャ）を使う", ID_LIGATURES, 130, y += 30);
    heading(window, "エディタ", 12, y += 34);
    check(window, "Reml の色分け", ID_HIGHLIGHT, 130, y += 22);
    check(window, "行番号を表示", ID_NUMBERS, 130, y += 24);
    check(window, "改行で括弧に合わせて字下げする", ID_AUTO_INDENT, 130, y += 24);
    combo(window, "字下げの幅:", ID_INDENT, 12, y += 28);
    combo(window, "キーの長押し:", ID_REPEAT, 12, y += 30);
    combo(window, "開始までの時間:", ID_DELAY, 12, y += 30);
    combo(window, "リピート間隔:", ID_INTERVAL, 12, y += 30);

    y = 12;
    heading(window, "キー操作", 400, y);
    combo(window, "キー操作:", ID_KEYMAP, 390, y += 24);
    check(window, "Vim: ノーマルモードでは日本語入力を切る", ID_VIM_IME, 410, y += 30);
    check(window, "Vim: ヤンクと削除をクリップボードと共有", ID_VIM_CLIPBOARD, 410, y += 24);
    combo(window, "Vim の Esc の別入力:", ID_VIM_ESCAPE, 390, y += 28);
    check(window, "Emacs: キルとコピーをクリップボードと共有", ID_EMACS_CLIPBOARD, 410, y += 34);
    check(window, "Emacs: Alt キーを Meta にする", ID_EMACS_ALT, 410, y += 24);
    check(window, "Emacs: ESC の次のキーを Meta にする", ID_EMACS_ESCAPE, 410, y += 24);
    heading(window, "解析", 400, y += 36);
    check(window, "解析とエラー表示（言語サーバーと保存時のチェック）", ID_ANALYSIS, 410, y += 22);
    heading(window, "ツール（空欄は既定）", 400, y += 36);
    control(window, L"STATIC", "reml:", 0, 0, 410, y += 24, 320, 18);
    control(window, L"EDIT", "", ES_AUTOHSCROLL | WS_TABSTOP, ID_REML, 410, y += 18, 350, 24);
    control(window, L"STATIC", "reml_frontend:", 0, 0, 410, y += 30, 320, 18);
    control(window, L"EDIT", "", ES_AUTOHSCROLL | WS_TABSTOP, ID_FRONTEND, 410, y += 18, 350, 24);

    static const char *const modes[] = {"システムに合わせる", "ライト", "ダーク"};
    static const char *const faces[] = {"等幅フォント", "標準フォント"};
    static const char *const keymaps[] = {"標準", "Vim", "Emacs"};
    static const char *const escapes[] = {"なし", "jj", "jk"};
    static const char *const repeats[] = {"OS の標準", "アプリ独自"};
    for (int i = 0; i < 2; ++i) put(window, ID_REPEAT, repeats[i]);
    for (int i = 0; i < 3; ++i) put(window, ID_MODE, modes[i]);
    for (int i = 0; i < THEME_COUNT; ++i) put(window, ID_THEME, theme_title(i));
    for (int i = 0; i < 2; ++i) put(window, ID_FACE, faces[i]);
    for (int i = 0; i < 3; ++i) put(window, ID_KEYMAP, keymaps[i]);
    for (int i = 0; i < 3; ++i) put(window, ID_VIM_ESCAPE, escapes[i]);
    app->preferences = window;
    fill(window);
    dark_settings(app);
    ShowWindow(window, SW_SHOW);
    SetFocus(GetDlgItem(window, ID_MODE));
}
