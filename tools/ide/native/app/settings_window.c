#include "settings_window.h"

#include "theme.h"

#include <libcocoa/entry.h>
#include <libcocoa/grid_view.h>
#include <libcocoa/interface.h>
#include <libcocoa/native.h>
#include <libcocoa/popup_button.h>
#include <libcocoa/preference_tabs.h>
#include <libcocoa/windows.h>
#include <textlayout/textlayout.h>

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static const double WIDTH = 540, NOTE_WIDTH = 300;
static const int HEIGHTS[] = {120, 140, 150, 160, 180, 200};
static const int DELAYS[] = {150, 200, 250, 300, 400, 500, 700, 1000};
static const int INTERVALS[] = {15, 20, 30, 40, 50, 80, 100, 150};
static const int INDENTS[] = {1, 2, 3, 4, 5, 6, 7, 8};
enum { SIZE_COUNT = 13, HEIGHT_COUNT = sizeof(HEIGHTS) / sizeof(HEIGHTS[0]),
       DELAY_COUNT = sizeof(DELAYS) / sizeof(DELAYS[0]), INTERVAL_COUNT = sizeof(INTERVALS) / sizeof(INTERVALS[0]),
       INDENT_COUNT = sizeof(INDENTS) / sizeof(INDENTS[0]) };

/* A pop-up of font families after the system's own, which is first. */
typedef struct {
    libcocoa_ref button;
    char **families;
    size_t count;
} font_choice;

/* A pop-up of numbers, which also holds a stored one that is not listed. */
typedef struct {
    libcocoa_ref button;
    int values[SIZE_COUNT + 1]; /* The longest list and the stored one. */
    size_t count;
} number_choice;

struct settings_window {
    libcocoa_ref window, analysis, highlight;
    libcocoa_ref mode, theme, face, ligatures, line_numbers, auto_indent, repeat, keymap, vim_ime, vim_clipboard, vim_escape;
    libcocoa_ref emacs_clipboard, emacs_option_meta, emacs_escape_meta, reml_path, frontend_path;
    number_choice delay, interval, indent;
    font_choice mono, standard;
    number_choice size, height;
    ide_settings settings;
    settings_changed changed;
    void *context;
    bool placed;
};

static int chosen_number(const number_choice *choice, int fallback)
{
    const ptrdiff_t index = libcocoa_popup_button_selected_index(choice->button);
    return index >= 0 && (size_t)index < choice->count ? choice->values[index] : fallback;
}

static void chosen_family(const font_choice *choice, char *name)
{
    const ptrdiff_t index = libcocoa_popup_button_selected_index(choice->button);
    if (index == 0) name[0] = '\0';
    if (index > 0 && (size_t)index <= choice->count) {
        snprintf(name, FONT_NAME_LIMIT, "%s", choice->families[index - 1]);
    }
}

/* The times only apply to the IDE's own repetition. */
static void enable_times(settings_window *window)
{
    libcocoa_control_set_enabled(window->delay.button, window->settings.own_repeat);
    libcocoa_control_set_enabled(window->interval.button, window->settings.own_repeat);
}

/* Any control's action reads them all. */
static void entered(libcocoa_ref field, char *out)
{
    libcocoa_ref text = libcocoa_entry_copy_text(field);
    const char *utf8 = text ? libcocoa_string_utf8(text) : NULL;
    if (utf8 && strlen(utf8) < TOOL_PATH_LIMIT) {
        /* Blanks around a pasted path are not part of it. */
        while (*utf8 == ' ') ++utf8;
        snprintf(out, TOOL_PATH_LIMIT, "%s", utf8);
        for (size_t n = strlen(out); n && out[n - 1] == ' '; --n) out[n - 1] = '\0';
    }
    if (text) libcocoa_release(text);
}

static void chosen(void *context)
{
    settings_window *window = context;
    ide_settings *settings = &window->settings;
    entered(window->reml_path, settings->reml_path);
    entered(window->frontend_path, settings->frontend_path);
    settings->analysis = libcocoa_checkbox_checked(window->analysis);
    settings->highlight = libcocoa_checkbox_checked(window->highlight);
    settings->ligatures = libcocoa_checkbox_checked(window->ligatures);
    settings->mode = (ide_mode)libcocoa_popup_button_selected_index(window->mode);
    settings->theme = (int)libcocoa_popup_button_selected_index(window->theme);
    settings->proportional = libcocoa_popup_button_selected_index(window->face) == 1;
    settings->font_size = chosen_number(&window->size, settings->font_size);
    settings->line_percent = chosen_number(&window->height, settings->line_percent);
    chosen_family(&window->mono, settings->mono_font);
    chosen_family(&window->standard, settings->standard_font);
    settings->line_numbers = libcocoa_checkbox_checked(window->line_numbers);
    settings->auto_indent = libcocoa_checkbox_checked(window->auto_indent);
    const size_t keymap = libcocoa_popup_button_selected_index(window->keymap);
    settings->keymap = keymap == 2 ? KEYMAP_EMACS : keymap == 1 ? KEYMAP_VIM : KEYMAP_STANDARD;
    settings->emacs_clipboard = libcocoa_checkbox_checked(window->emacs_clipboard);
    settings->emacs_option_meta = libcocoa_checkbox_checked(window->emacs_option_meta);
    settings->emacs_escape_meta = libcocoa_checkbox_checked(window->emacs_escape_meta);
    settings->vim_ime = libcocoa_checkbox_checked(window->vim_ime);
    settings->vim_clipboard = libcocoa_checkbox_checked(window->vim_clipboard);
    settings->vim_escape = (int)libcocoa_popup_button_selected_index(window->vim_escape);
    libcocoa_control_set_enabled(window->vim_ime, settings->keymap == KEYMAP_VIM);
    libcocoa_control_set_enabled(window->vim_clipboard, settings->keymap == KEYMAP_VIM);
    libcocoa_control_set_enabled(window->vim_escape, settings->keymap == KEYMAP_VIM);
    libcocoa_control_set_enabled(window->emacs_clipboard, settings->keymap == KEYMAP_EMACS);
    libcocoa_control_set_enabled(window->emacs_option_meta, settings->keymap == KEYMAP_EMACS);
    libcocoa_control_set_enabled(window->emacs_escape_meta, settings->keymap == KEYMAP_EMACS);
    settings->indent_width = chosen_number(&window->indent, settings->indent_width);
    settings->own_repeat = libcocoa_popup_button_selected_index(window->repeat) == 1;
    settings->repeat_delay = chosen_number(&window->delay, settings->repeat_delay);
    settings->repeat_interval = chosen_number(&window->interval, settings->repeat_interval);
    enable_times(window);
    window->changed(window->context, *settings);
}

static libcocoa_ref popup(settings_window *window, const char *const *titles, size_t count, size_t selected)
{
    libcocoa_ref button = libcocoa_popup_button_create(titles, count);
    if (!button) return NULL;
    libcocoa_popup_button_select(button, (ptrdiff_t)selected);
    libcocoa_popup_button_set_callback(button, chosen, window);
    return button;
}

static bool create_fonts(settings_window *window, font_choice *choice, bool fixed_pitch, const char *current)
{
    static const char *const first[] = {"システム（既定）"};
    choice->button = popup(window, first, 1, 0);
    choice->families = tl_families(fixed_pitch, &choice->count);
    if (!choice->button || !choice->families) return false;
    size_t selected = 0;
    for (size_t i = 0; i < choice->count; ++i) {
        libcocoa_popup_button_append(choice->button, choice->families[i]);
        if (!strcmp(choice->families[i], current)) selected = i + 1;
    }
    if (*current && !selected) {
        /* A font that is no longer installed stays chosen. */
        char **grown = realloc(choice->families, (choice->count + 1) * sizeof(*grown));
        char *copy = grown ? strdup(current) : NULL;
        if (grown) choice->families = grown;
        if (copy && libcocoa_popup_button_append(choice->button, copy)) {
            choice->families[choice->count++] = copy;
            selected = choice->count;
        } else {
            free(copy);
        }
    }
    libcocoa_popup_button_select(choice->button, (ptrdiff_t)selected);
    return true;
}

static bool create_numbers(settings_window *window, number_choice *choice, const int *values, size_t count,
                           int current, const char *format, double scale)
{
    size_t selected = 0;
    bool placed = false;
    for (size_t i = 0; i <= count; ++i) {
        if (!placed && (i == count || values[i] >= current)) {
            if (i == count || values[i] != current) choice->values[choice->count++] = current;
            selected = i;
            placed = true;
        }
        if (i < count) choice->values[choice->count++] = values[i];
    }
    choice->button = popup(window, NULL, 0, 0);
    if (!choice->button) return false;
    for (size_t i = 0; i < choice->count; ++i) {
        char title[32];
        snprintf(title, sizeof(title), format, choice->values[i] / scale);
        libcocoa_popup_button_append(choice->button, title);
    }
    libcocoa_popup_button_select(choice->button, (ptrdiff_t)selected);
    return true;
}

/* Labels on the right of the first column and the choices beside them. A NULL
 * name leaves the label empty, for an explanation under a choice. */
static libcocoa_ref form(const char *const *names, const libcocoa_ref *choices, size_t count)
{
    libcocoa_ref cells[24];
    if (count > 12) return NULL;
    for (size_t i = 0; i < count; ++i) {
        cells[2 * i] = libcocoa_control_label(names[i] ? names[i] : "");
        cells[2 * i + 1] = choices[i];
        if (!cells[2 * i] || !choices[i]) return NULL;
    }
    libcocoa_ref grid = libcocoa_grid_create(count, 2, cells, 8, 8);
    if (!grid) return NULL;
    libcocoa_grid_column_set_placement(grid, 0, LIBCOCOA_GRID_PLACEMENT_TRAILING);
    for (size_t i = 0; i < count; ++i) libcocoa_grid_row_set_baseline(grid, i, LIBCOCOA_GRID_BASELINE_FIRST);
    return grid;
}

static libcocoa_ref explanation(const char *text)
{
    libcocoa_ref note = libcocoa_control_wrapping_label(text);
    if (!note) return NULL;
    libcocoa_label_set_font_size(note, 11);
    libcocoa_label_set_preferred_width(note, NOTE_WIDTH);
    return note;
}

static libcocoa_ref appearance_pane(settings_window *window)
{
    const ide_settings *settings = &window->settings;
    static const char *const modes[] = {"システムに合わせる", "ライト", "ダーク"};
    static const char *const faces[] = {"等幅フォント", "標準フォント"};
    const char *themes[THEME_COUNT];
    for (int i = 0; i < THEME_COUNT; ++i) themes[i] = theme_title(i);
    window->mode = popup(window, modes, 3, (size_t)settings->mode);
    window->theme = popup(window, themes, THEME_COUNT, (size_t)settings->theme);
    window->face = popup(window, faces, 2, settings->proportional);
    window->ligatures = libcocoa_control_checkbox("合字（リガチャ）を使う", settings->ligatures, chosen, window);
    if (!create_fonts(window, &window->mono, true, settings->mono_font) ||
        !create_fonts(window, &window->standard, false, settings->standard_font) ||
        !create_numbers(window, &window->size, settings_font_sizes(&(size_t){0}), SIZE_COUNT, settings->font_size, "%.0f pt", 1) ||
        !create_numbers(window, &window->height, HEIGHTS, HEIGHT_COUNT, settings->line_percent, "%.1f 倍",
                        100)) return NULL;
    const char *const names[] = {"外観モード:", "テーマ:", "本文のフォント:", "等幅フォント:", "標準フォント:",
                                 "文字サイズ:", "行の高さ:", "合字:", NULL};
    const libcocoa_ref choices[] = {
        window->mode, window->theme, window->face, window->mono.button, window->standard.button,
        window->size.button, window->height.button, window->ligatures,
        explanation("合字を持つフォントでだけ表示が変わります。出力欄は常に等幅フォントです。")};
    return form(names, choices, 9);
}

static libcocoa_ref editor_pane(settings_window *window)
{
    const ide_settings *settings = &window->settings;
    static const char *const repeats[] = {"OS の標準", "アプリ独自のキーリピート"};
    window->highlight = libcocoa_control_checkbox("Reml の色分け", settings->highlight, chosen, window);
    window->line_numbers = libcocoa_control_checkbox("行番号を表示", settings->line_numbers, chosen, window);
    window->auto_indent = libcocoa_control_checkbox("改行で括弧に合わせて字下げする", settings->auto_indent, chosen, window);
    window->repeat = popup(window, repeats, 2, settings->own_repeat);
    if (!create_numbers(window, &window->indent, INDENTS, INDENT_COUNT, settings->indent_width, "%.0f 個", 1) ||
        !create_numbers(window, &window->delay, DELAYS, DELAY_COUNT, settings->repeat_delay, "%.0f ms", 1) ||
        !create_numbers(window, &window->interval, INTERVALS, INTERVAL_COUNT, settings->repeat_interval,
                        "%.0f ms", 1)) return NULL;
    enable_times(window);
    const char *const names[] = {"表示:", NULL, NULL, "改行:", NULL, "字下げのスペース:", NULL, "キーの長押し:",
                                 "開始までの時間:", "リピート間隔:", NULL};
    const libcocoa_ref choices[] = {
        window->highlight, explanation("オフにすると字句解析を行いません。"), window->line_numbers,
        window->auto_indent,
        explanation("オンでは、開き括弧の後で 1 段深く、閉じ括弧の前で外側の行の深さに合わせます。"
                    "オフでは、改行した行と同じ深さにするだけです。"),
        window->indent.button, explanation("Tab、字下げ、字下げ解除で使う数です。入力済みの本文は変わりません。"),
        window->repeat, window->delay.button, window->interval.button,
        explanation("「アプリ独自」では、押し続けたキーを上の時間で繰り返し入力します。長押しで文字の候補は"
                    "表示されません。⌘ を押しながらのキーは OS の設定に従います。")};
    return form(names, choices, 11);
}

static libcocoa_ref keys_pane(settings_window *window)
{
    const ide_settings *settings = &window->settings;
    static const char *const keymaps[] = {"標準", "Vim", "Emacs"};
    static const char *const escapes[] = {"なし", "jj", "jk"};
    window->keymap = popup(window, keymaps, 3, (size_t)settings->keymap);
    window->vim_ime = libcocoa_control_checkbox("ノーマルモードでは入力ソースを英数にする", settings->vim_ime, chosen, window);
    window->vim_clipboard = libcocoa_control_checkbox("ヤンクと削除をシステムのクリップボードと共有する", settings->vim_clipboard, chosen, window);
    window->vim_escape = popup(window, escapes, 3, (size_t)settings->vim_escape);
    window->emacs_clipboard = libcocoa_control_checkbox("キルとコピーをシステムのクリップボードと共有する", settings->emacs_clipboard, chosen, window);
    window->emacs_option_meta = libcocoa_control_checkbox("Option キーを Meta として使う", settings->emacs_option_meta, chosen, window);
    window->emacs_escape_meta = libcocoa_control_checkbox("ESC の次のキーを Meta 付きとして扱う", settings->emacs_escape_meta, chosen, window);
    libcocoa_control_set_enabled(window->vim_ime, settings->keymap == KEYMAP_VIM);
    libcocoa_control_set_enabled(window->vim_clipboard, settings->keymap == KEYMAP_VIM);
    libcocoa_control_set_enabled(window->vim_escape, settings->keymap == KEYMAP_VIM);
    libcocoa_control_set_enabled(window->emacs_clipboard, settings->keymap == KEYMAP_EMACS);
    libcocoa_control_set_enabled(window->emacs_option_meta, settings->keymap == KEYMAP_EMACS);
    libcocoa_control_set_enabled(window->emacs_escape_meta, settings->keymap == KEYMAP_EMACS);
    const char *const names[] = {"キー操作:", NULL, "Vim:", NULL, "Esc の別入力:", NULL, "Emacs:", NULL, NULL, NULL};
    const libcocoa_ref choices[] = {
        window->keymap,
        explanation("Vim と Emacs では、⌘ を押すキーと、日本語入力の変換中のキーは、これまでどおりに働きます。"),
        window->vim_ime, window->vim_clipboard, window->vim_escape,
        explanation("Vim では、ノーマル・ビジュアル・挿入の各モードと、d・c・y などの操作、"
                    "テキストオブジェクト、レジスタ、検索、:s などの Ex コマンドが使えます。"
                    "f・t・r の引数に日本語の文字は入力できません。"),
        window->emacs_clipboard, window->emacs_option_meta, window->emacs_escape_meta,
        explanation("Emacs では、C-f C-b C-n C-p などの移動、C-k C-w C-y のキルとヤンク、C-SPC のマーク、"
                    "C-x の続きのキー（C-x C-s で保存）、M-f M-d などが使えます。C-SPC は macOS の入力ソース切り替えと"
                    "重なるので、システム設定のキーボードショートカットで無効にしてください。")};
    return form(names, choices, 10);
}

static libcocoa_ref tools_pane(settings_window *window)
{
    const ide_settings *settings = &window->settings;
    window->reml_path = libcocoa_control_entry("既定の reml", 420);
    window->frontend_path = libcocoa_control_entry("既定の reml_frontend", 420);
    if (!window->reml_path || !window->frontend_path) return NULL;
    libcocoa_entry_set_text(window->reml_path, settings->reml_path);
    libcocoa_entry_set_text(window->frontend_path, settings->frontend_path);
    libcocoa_entry_set_change_callback(window->reml_path, chosen, window);
    libcocoa_entry_set_change_callback(window->frontend_path, chosen, window);
    const char *const names[] = {"reml:", "reml_frontend:", NULL};
    const libcocoa_ref choices[] = {
        window->reml_path, window->frontend_path,
        explanation("実行（⌘R）、チェック、言語サーバーが使う実行ファイルの場所です。空欄では既定の場所を使います。"
                    "reml_frontend は reml の `run` と `check` も使うので、release ビルドを指すと速くなります。"
                    "環境変数 REML_CLI と REML_LSP が設定されていれば、そちらが先に使われます。"
                    "存在しない場所を指すと、その設定は無視して既定を使います。")};
    return form(names, choices, 3);
}

static libcocoa_ref choice_pane(const char *name, libcocoa_ref choice, const char *text)
{
    const char *const names[] = {name, NULL};
    const libcocoa_ref choices[] = {choice, explanation(text)};
    return form(names, choices, 2);
}

/* The window and its controls live as long as the application. */
settings_window *settings_window_create(ide_settings settings, settings_changed changed, void *context)
{
    settings_window *window = calloc(1, sizeof(*window));
    if (!window) return NULL;
    window->settings = settings;
    window->changed = changed;
    window->context = context;
    window->window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, WIDTH, 100, "設定");
    window->analysis = libcocoa_control_checkbox("解析とエラー表示", settings.analysis, chosen, window);
    const libcocoa_preference_pane panes[] = {
        {"外観", "paintpalette", appearance_pane(window)},
        {"エディタ", "square.and.pencil", editor_pane(window)},
        {"キー操作", "keyboard", keys_pane(window)},
        {"ツール", "wrench", tools_pane(window)},
        {"解析", "stethoscope",
         choice_pane("言語サーバー:", window->analysis,
                     "言語サーバーによる解析と、保存時の型チェックを行います。オフにすると言語サーバーを終了し、"
                     "補完は開いているファイルの単語だけになります。")},
    };
    if (!window->window || !panes[0].view || !panes[1].view || !panes[2].view || !panes[3].view || !panes[4].view ||
        !libcocoa_window_set_preference_tabs(window->window, panes, 5, WIDTH)) {
        free(window);
        return NULL;
    }
    return window;
}

void settings_window_show(settings_window *window)
{
    if (!window) return;
    if (!window->placed) libcocoa_window_center(window->window);
    window->placed = true;
    libcocoa_window_focus(window->window);
}

void settings_window_set_font_size(settings_window *window, int size)
{
    if (!window) return;
    window->settings.font_size = size;
    for (size_t i = 0; i < window->size.count; ++i) {
        if (window->size.values[i] == size) libcocoa_popup_button_select(window->size.button, (ptrdiff_t)i);
    }
}

void settings_window_set_line_numbers(settings_window *window, bool shown)
{
    if (!window) return;
    window->settings.line_numbers = shown;
    libcocoa_checkbox_set_checked(window->line_numbers, shown);
}

bool settings_window_close_if_key(settings_window *window)
{
    if (!window || !libcocoa_window_is_key(window->window)) return false;
    libcocoa_window_request_close(window->window);
    return true;
}
