/* The Windows application, so far: a window that shows a text in the editor and
 * answers the pointer, the wheel and the editing keys. Typing text, the IME,
 * saving, tabs and the rest follow.
 *
 *   reml-ide [file] [steps] [--answer n] [--dump text.txt] [--capture picture.png --seconds n]
 *
 * The steps drive the window the way a person would, through its message queue,
 * one every 150 ms: --type TEXT, --key back|enter|left|right|up|down|home|end|delete,
 * --click X,Y (pixels of the window's content), --wheel LINES (negative
 * scrolls down), --chord ctrl+s (real keys through the system's input queue),
 * --save-as PATH, --close. With --answer n, questions are answered with button
 * n (counting from 0) without being shown. Afterwards the text is written by --dump, and the window, as a
 * PNG, by --capture, which closes it after n seconds (3 at first). */

#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <shellapi.h>
#include <objbase.h>

#include "app.h"
#include "disk.h"
#include "input_source.h"

#include <dwmapi.h>

#include "complete.h"
#include "editor.h"
#include "highlight.h"
#include "lsp.h"
#include "output.h"
#include "problems.h"
#include "rows.h"
#include "session.h"
#include "tabs.h"
#include "task.h"
#include "theme.h"
#include "file.h"
#include "fileops.h"
#include "platform.h"
#include "platform_win32.h"

#include <ctype.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <ime/ime.h>
#include <ime/ime_win32.h>
#include <commctrl.h>
#include <filedialogbridge/windows.h>
#include <uisurface/win32.h>
#include <windowhost/input.h>
#include <windowhost/win32.h>

enum { BLINK_MS = 530 };

enum { MIN_TREE = 100, MIN_PANEL = 60, MIN_EDITOR_WIDTH = 240, MIN_EDITOR_HEIGHT = 80, EDGE = 4,
       TAB_PADDING = 8, PANEL_HEIGHT = 180, ANALYSIS_LIMIT = 1024 * 1024, POPUP_ROWS = 10, INDENT_WIDTH = 4 };
static const double POPUP_WIDTH = 440;
static const double CHANGE_DELAY = 0.25;


/* What to do once unsaved changes are out of the way. */
typedef enum { THEN_NOTHING, THEN_QUIT, THEN_OPEN, THEN_CLOSE_TAB, THEN_RUN, THEN_CHECK } next_action;

static const char sample[] =
    "// Reml IDE (Windows)\n"
    "// 日本語の表示と、ポインターとホイールの操作を確かめる窓です。\n"
    "fn 合計(値: List<Int>) -> Int = 値 |> fold(0, (a, b) => a + b)\n"
    "\n"
    "fn main() {\n"
    "    let 名前 = \"世界\"\n"
    "    println(\"こんにちは、${名前}！ 😀\")\n"
    "}\n";

typedef enum { STEP_TYPE, STEP_KEY, STEP_CLICK, STEP_WHEEL, STEP_CHORD, STEP_SAVE_AS, STEP_CLOSE, STEP_OPEN, STEP_MENU, STEP_CONTEXT, STEP_DRAG, STEP_MIDDLE, STEP_HOLD, STEP_RUN, STEP_CHECK } step_kind;
typedef struct { step_kind kind; const char *text; int a, b, pick; } step;
enum { MAX_STEPS = 64 };
static step steps[MAX_STEPS];
static size_t step_count, step_next;

static void fail(const char *what)
{
    fprintf(stderr, "reml-ide: %s\n", what);
    exit(1);
}

static void update_title(app_state *app)
{
    const bool modified = editor_modified(app->tab->ed);
    const char *name = file_name(&app->tab->file);
    char title[PATH_MAX + 64];
    snprintf(title, sizeof(title), "%s%s - Reml IDE", modified ? "*" : "", name ? name : "無題");
    if (strcmp(title, app->title) && app->window) {
        snprintf(app->title, sizeof(app->title), "%s", title);
        wchar_t *wide = win_wide(title);
        if (wide) SetWindowTextW(wh_win32_window(app->window), wide);
        free(wide);
    }
}

static double tab_bar_height(const app_state *app)
{
    return rows_height(app->list_painter) + TAB_PADDING;
}

static double tab_text_width(void *context, const char *label)
{
    return rows_text_width(((app_state *)context)->list_painter, label);
}

static void paint_tabs(app_state *app, uisurface_rect area)
{
    tabs_arrange(app->tabs, area.width, tab_text_width, app);
    const double offset = tabs_offset(app->tabs);
    rows_paint(app->list_painter, app->surface, area, 0, NULL, 0, app->theme->status);
    const uisurface_rect bottom = {area.x, area.y + area.height - 1, area.width, 1};
    rows_paint(app->list_painter, app->surface, bottom, 0, NULL, 0, app->theme->separator);
    for (size_t i = 0; i < tabs_count(app->tabs); ++i) {
        const tab *one = tabs_at(app->tabs, i);
        const double left = one->x - offset, right = left + one->width;
        const double from = left > 0 ? left : 0, to = right < area.width ? right : area.width;
        if (to - from < 1) continue;
        const bool active = one == app->tab;
        char label[512];
        tabs_label(app->tabs, one, label, sizeof(label));
        /* A tab cut off at the right has no close button to show. */
        const row_item item = {.text = label, .indent = (float)(left - from),
                               .note = right > area.width ? NULL : editor_modified(one->ed) ? "● ×" : "×",
                               .color = active ? app->theme->foreground : app->theme->dim};
        const uisurface_rect body = {area.x + from, area.y, to - from, area.height - (active ? 0 : 1)};
        rows_paint(app->list_painter, app->surface, body, -TAB_PADDING / 2, &item, 1,
                   active ? app->theme->background : app->theme->status);
        if (right <= area.width) {
            const uisurface_rect edge = {area.x + right - 1, area.y, 1, area.height};
            rows_paint(app->list_painter, app->surface, edge, 0, NULL, 0, app->theme->separator);
        }
    }
}

static void keep_due(void *context)
{
    app_state *app = context;
    app->keep_timer = NULL;
    if (app->keep && session_stale(app->keep, app->tabs, app->tab, explorer_root(app->files)))
        session_write(app->keep, app->tabs, app->tab, explorer_root(app->files), false);
}

/* What is open and unsaved goes to disk shortly after a change, so that a crash loses nothing. */
static void schedule_keep(app_state *app)
{
    if (app->keep && !app->keep_timer) app->keep_timer = platform_after(1.0, keep_due, app);
}

static void schedule_analysis(app_state *app);
static void status_text(app_state *app, char *out, size_t capacity);
static bool save(app_state *app, next_action after);
static void show_dialog(app_state *app, filedialogbridge_kind kind, next_action after);
static void analyse_document(app_state *app);
static void check_saved(app_state *app);
static void sync_disk(app_state *app);
static uisurface_rect popup_area(app_state *app, uisurface_rect within);
static void paint_popup(app_state *app);
static bool note_shown(const app_state *app);

/* Whole units, and the limit wins in a window too small for the minimum. */
static double between(double value, double minimum, double maximum)
{
    if (value < minimum) value = minimum;
    if (value > maximum) value = maximum;
    return value > 0 ? (double)(long)value : 0;
}

/* The pointer's shape: text over the editors, and arrows on the edges that move. */
static void set_cursors(app_state *app, uisurface_rect editing, uisurface_rect panel, double height)
{
    wh_cursor_area areas[4];
    size_t n = 0;
    areas[n++] = (wh_cursor_area){editing.x, editing.y, editing.width, editing.height, WH_CURSOR_TEXT};
    if (panel.height > 0) {
        areas[n++] = (wh_cursor_area){panel.x, panel.y, panel.width, panel.height, WH_CURSOR_TEXT};
        const double top = app->strip_height > 0 ? app->strip_top : panel.y - EDGE;
        areas[n++] = (wh_cursor_area){panel.x, top, panel.width,
                                      app->strip_height > 0 ? app->strip_height : 2 * EDGE, WH_CURSOR_RESIZE_UP_DOWN};
    }
    if (app->left > 0)
        areas[n++] = (wh_cursor_area){app->left - 1, 0, EDGE + 1, height, WH_CURSOR_RESIZE_LEFT_RIGHT};
    wh_input_set_cursor_areas(app->input, areas, n);
}

void paint(app_state *app)
{
    box_changed(app);
    find_changed(app);
    if (app->surface) {
        const uisurface_metrics metrics = uisurface_get_metrics(app->surface);
        const double left = app->tree_shown && explorer_root(app->files)
                                ? between(app->tree_wanted, MIN_TREE, metrics.width - MIN_EDITOR_WIDTH) : 0;
        const double width = metrics.width - left;
        app->left = left;
        const double bar = tab_bar_height(app);
        const double room = metrics.height - bar;
        const double below = app->panel_shown ? between(app->panel_wanted, MIN_PANEL,
                                                        room - rows_height(app->list_painter) - MIN_EDITOR_HEIGHT) : 0;
        app->panel_top = metrics.height - below;
        paint_tabs(app, (uisurface_rect){left, 0, width, bar});
        size_t marked;
        const editor_mark *marks = problems_marks(app->tab->found, &marked);
        editor_set_marks(app->tab->ed, marks, marked);
        char line[600];
        status_text(app, line, sizeof(line));
        const double strip = line[0] || app->settings.analysis ? rows_height(app->list_painter) : 0;
        const double find = find_height(app);
        const double height = room - below - strip - find;
        const double top = bar + find;
        editor_set_frame(app->tab->ed, left, top, width, height);
        app->strip_top = top + height;
        app->strip_height = strip;
        if (app->input)
            set_cursors(app, (uisurface_rect){left + EDGE, top, width - EDGE, height},
                        (uisurface_rect){left, metrics.height - below, width, below}, metrics.height);
        if (app->box.mode != BOX_NONE || app->box_drawn) editor_invalidate(app->tab->ed); /* Under the box. */
        app->box_drawn = app->box.mode != BOX_NONE;
        editor_render(app->tab->ed, app->surface);
        const uisurface_rect popup = popup_area(app, (uisurface_rect){left, top, width, height});
        if (app->popup.width > 0 && memcmp(&popup, &app->popup, sizeof(popup))) {
            editor_invalidate(app->tab->ed); /* Uncover what the list was over. */
            editor_render(app->tab->ed, app->surface);
        }
        app->popup = popup;
        if (popup.width > 0) paint_popup(app);
        if (strip) {
            const row_item item = {.text = line, .indent = TAB_PADDING, .color = app->theme->foreground};
            rows_paint(app->list_painter, app->surface, (uisurface_rect){left, top + height, width, strip}, 0,
                       &item, 1, app->theme->status);
        }
        if (below) {
            editor_set_frame(app->panel, left, metrics.height - below, width, below);
            editor_render(app->panel, app->surface);
        }
        if (left) tree_paint(app, (uisurface_rect){0, 0, left - 1, metrics.height});
        find_paint(app, (uisurface_rect){left, bar, width, find});
        box_paint(app, (uisurface_rect){left, bar, width, height + find});
    }
    update_title(app);
    schedule_keep(app);
    schedule_analysis(app);
    access_changed(app);
}

static void redraw(void *context, uisurface *surface, uisurface_result result)
{
    app_state *app = context;
    (void)surface;
    if (result != UISURFACE_OK) return;
    editor_invalidate(app->tab->ed); /* A new size or scale is a new picture. */
    paint(app);
    if (app->ime) ime_context_notify_layout_changed(app->ime);
}

editor *focused_editor(app_state *app)
{
    if (app->box.mode != BOX_NONE) return app->box.field;
    return app->find_focus ? app->find_field[app->find_focus - 1] : app->tab->ed;
}

bool busy(const app_state *app) { return app->asking || app->dialog; }

void relayout(app_state *app)
{
    editor_invalidate(app->tab->ed);
    editor_invalidate(app->panel);
    paint(app);
}

static void blink(void *context)
{
    app_state *app = context;
    platform_cancel(app->blink);
    app->blink = NULL;
    if (!app->focused) return;
    app->caret_on = !app->caret_on;
    editor_set_caret_visible(focused_editor(app), app->caret_on);
    paint(app);
    app->blink = platform_after(BLINK_MS / 1000.0, blink, app);
}

/* The caret shows, and blinks again from now. */
void hold_caret(app_state *app)
{
    platform_cancel(app->blink);
    app->blink = NULL;
    app->caret_on = true;
    editor_set_caret_visible(focused_editor(app), true);
    if (app->focused) app->blink = platform_after(BLINK_MS / 1000.0, blink, app);
}

/* A composition ends before the caret moves or the text is edited some other way. */
void end_composition(app_state *app)
{
    if (app->ime && editor_document(focused_editor(app))->composing) ime_context_commit(app->ime);
}

static void text_changed(app_state *app)
{
    if (app->ime) ime_context_notify_text_changed(app->ime);
}

/* The text or the caret changed in a way the input method and the screen are told about. */
void edited(app_state *app)
{
    text_changed(app);
    hold_caret(app);
    paint(app);
}

/* The input method edited the editor. */
static void ime_edited(void *context)
{
    app_state *app = context;
    if (completion_open(app->suggest))
        completion_update(app->suggest, editor_document(app->tab->ed), app->suggest_waiting);
    hold_caret(app);
    paint(app);
}

static LRESULT CALLBACK ime_filter(HWND window, UINT message, WPARAM wparam, LPARAM lparam, UINT_PTR id,
                                   DWORD_PTR surface)
{
    (void)id;
    app_state *app = (app_state *)surface;
    static WCHAR high;
    static bool alt_used;
    LRESULT result;
    if (dark_message(window, message, wparam, lparam, &result)) return result;
    if (message == WM_SYSCOLORCHANGE) restyle(app); /* High contrast came or went. */
    if (message == WM_CHAR) {
        const WCHAR unit = (WCHAR)wparam;
        if (IS_HIGH_SURROGATE(unit)) {
            high = unit; /* Kept for the input method until the pair is known. */
        } else {
            const uint32_t code = IS_LOW_SURROGATE(unit) && high
                                      ? 0x10000u + (((uint32_t)high - 0xd800u) << 10) + (unit - 0xdc00u) : unit;
            high = 0;
            if (keys_char(app, code)) return 0;
        }
    }
    /* A key with Alt that was taken must not also open the menu bar. */
    if ((message == WM_SYSKEYDOWN || message == WM_KEYDOWN) && wparam != VK_MENU && GetKeyState(VK_MENU) < 0)
        alt_used = true;
    if ((message == WM_SYSKEYUP || message == WM_KEYUP) && wparam == VK_MENU && alt_used) {
        alt_used = false;
        return 0;
    }
    if ((message == WM_LBUTTONDOWN || message == WM_MBUTTONDOWN) && GetKeyState(VK_MENU) < 0) alt_used = true;
    if (message == WM_COMMAND && !lparam) {
        menu_invoke(app, LOWORD(wparam));
        return 0;
    }
    if (message == WM_INITMENUPOPUP) menus_update(app, (HMENU)wparam);
    if (message == WM_SETTINGCHANGE && lparam && !wcscmp((const wchar_t *)lparam, L"ImmersiveColorSet"))
        platform_system_theme_changed();
    if (ime_win32_handle_message(app->ime_surface, message, wparam, &lparam, &result)) return result;
    return DefSubclassProc(window, message, wparam, lparam);
}

/* The input method asks the active editor, whichever tab that is. */
static ime_client active_client(const void *context)
{
    return editor_ime_client(focused_editor((app_state *)context));
}

static ime_result input_document(void *context, ime_document_info *out)
{
    const ime_client client = active_client(context);
    return client.get_document_info(client.userdata, out);
}

static ime_result input_text(void *context, uint64_t revision, ime_range range, char *out)
{
    const ime_client client = active_client(context);
    return client.get_text(client.userdata, revision, range, out);
}

static ime_result input_apply(void *context, const ime_transaction *transaction, uint64_t *revision)
{
    const ime_client client = active_client(context);
    return client.apply_transaction(client.userdata, transaction, revision);
}

static ime_result input_rect(void *context, ime_range range, ime_range *actual, ime_rect *out)
{
    const ime_client client = active_client(context);
    return client.get_text_rect(client.userdata, range, actual, out);
}

static ime_result input_hit(void *context, ime_point point, uint64_t *out)
{
    const ime_client client = active_client(context);
    return client.hit_test(client.userdata, point, out);
}

static ime_client forwarding_client(app_state *app)
{
    ime_client client = editor_ime_client(app->tab->ed);
    client.userdata = app;
    client.get_document_info = input_document;
    client.get_text = input_text;
    client.apply_transaction = input_apply;
    client.get_text_rect = input_rect;
    client.hit_test = input_hit;
    return client;
}

/* The keys moved between the document, the file list and the input box. */
void focus_changed(app_state *app)
{
    const bool box = app->box.mode != BOX_NONE, list = app->tree_focus && !box;
    if (list) app->find_focus = 0;
    const bool find = !box && app->find_focus;
    editor_set_focused(app->tab->ed, app->focused && !box && !list && !find);
    if (app->box.field) editor_set_focused(app->box.field, app->focused && box);
    for (int i = 0; i < 2; ++i) {
        if (app->find_field[i])
            editor_set_focused(app->find_field[i], app->focused && !box && app->find_focus == i + 1);
    }
    if (box || list || find) input_source_restore();
    else keys_focus(app, app->focused);
    if (app->ime) {
        if (app->focused && !list) ime_context_focus(app->ime);
        else ime_context_blur(app->ime);
        ime_context_notify_text_changed(app->ime);
        ime_context_notify_layout_changed(app->ime);
    }
    hold_caret(app);
    relayout(app);
}

/* ---- Tabs. */

static editor_style current_style(const app_state *app)
{
    const ide_settings *settings = &app->settings;
    return (editor_style){
        .font = {.family = settings->proportional ? settings->standard_font : settings->mono_font,
                 .size = settings->font_size, .proportional = settings->proportional,
                 .ligatures = settings->ligatures, .line_height = settings->line_percent / 100.0},
        .background = app->theme->background, .foreground = app->theme->foreground,
        .selection = app->theme->selection, .caret = app->theme->caret, .numbers = app->theme->dim,
        .found = app->theme->found};
}

static void set_up_editor(app_state *app, editor *ed)
{
    const editor_style style = current_style(app);
    editor_set_style(ed, &style);
    editor_set_line_numbers(ed, app->settings.line_numbers);
    editor_set_indent(ed, app->settings.indent_width);
    editor_set_auto_indent(ed, app->settings.auto_indent);
}

static void set_colouring(app_state *app, tab *one)
{
    if (app->settings.highlight && !one->colors) {
        one->colors = highlight_create(one->ed); /* NULL without the lexer. */
        if (!one->colors) return;
        highlight_set_colors(one->colors, app->theme->tokens);
        editor_set_highlighter(one->ed, highlight_line, one->colors);
        editor_set_quoted(one->ed, highlight_quoted, one->colors);
    } else if (!app->settings.highlight && one->colors) {
        editor_set_highlighter(one->ed, NULL, NULL);
        editor_set_quoted(one->ed, NULL, NULL);
        highlight_destroy(one->colors);
        one->colors = NULL;
    }
}

/* An empty tab beside the active one, not yet shown. */
tab *new_tab(app_state *app)
{
    editor *ed = editor_create("", 0);
    problems *found = problems_create();
    tab *added = ed && found ? tabs_add(app->tabs, ed, found) : NULL;
    if (!added) {
        problems_destroy(found);
        editor_destroy(ed);
        return NULL;
    }
    editor_on_ime_edit(ed, ime_edited, app);
    set_up_editor(app, ed);
    set_colouring(app, added);
    problems_set_colors(found, app->theme->error, app->theme->warning);
    keys_prepare_editor(app, ed);
    return added;
}

/* Gives everything the fonts and colours of the settings, in the dark or light
 * form of the theme. */
void restyle(app_state *app)
{
    const bool dark = platform_is_dark();
    app->theme = theme_get(app->settings.theme, dark);
    for (size_t i = 0; i < tabs_count(app->tabs); ++i) {
        tab *one = tabs_at(app->tabs, i);
        set_up_editor(app, one->ed);
        if (one->colors) highlight_set_colors(one->colors, app->theme->tokens);
        problems_set_colors(one->found, app->theme->error, app->theme->warning);
    }
    /* Output stays in the fixed pitch font so that its columns line up. */
    editor_style style = current_style(app);
    style.font.family = app->settings.mono_font;
    style.font.proportional = false;
    style.background = app->theme->panel;
    editor_set_style(app->panel, &style);
    editor *const fields[] = {app->box.field, app->find_field[0], app->find_field[1]};
    for (int i = 0; i < 3; ++i) {
        if (!fields[i]) continue;
        set_up_editor(app, fields[i]);
        editor_set_line_numbers(fields[i], false);
    }
    rows_set_note_color(app->list_painter, app->theme->dim);
    if (app->window) {
        dark_apply(app);
        relayout(app);
    }
}

static void appearance_changed(void *context, bool dark)
{
    (void)dark;
    restyle(context);
}

static void apply_appearance(app_state *app)
{
    static const platform_appearance appearances[] = {
        PLATFORM_APPEARANCE_SYSTEM, PLATFORM_APPEARANCE_LIGHT, PLATFORM_APPEARANCE_DARK};
    platform_set_appearance(appearances[app->settings.mode]);
    restyle(app);
}

static const char *tool_server(const app_state *app);
static void apply_tools(const app_state *app);

static void apply_key_repeat(app_state *app)
{
    const ide_settings *settings = &app->settings;
    if (!app->input) return;
    wh_input_set_key_repeat(app->input, settings->own_repeat ? settings->repeat_delay / 1000.0 : 0,
                            settings->own_repeat ? settings->repeat_interval / 1000.0 : 0);
}

void apply_settings(app_state *app, ide_settings settings)
{
    const ide_settings before = app->settings;
    if (!memcmp(&before, &settings, sizeof(before))) return;
    app->settings = settings;
    end_composition(app);
    for (size_t i = 0; i < tabs_count(app->tabs); ++i) set_colouring(app, tabs_at(app->tabs, i));
    const bool tools = strcmp(settings.reml_path, before.reml_path) ||
                       strcmp(settings.frontend_path, before.frontend_path);
    if (tools) apply_tools(app);
    if (tools || settings.analysis != before.analysis) {
        lsp_destroy(app->server);
        app->server = NULL;
        app->server_failed = false;
        if (!settings.analysis) {
            task_destroy(app->checker);
            app->checker = NULL;
            for (size_t i = 0; i < tabs_count(app->tabs); ++i) {
                tab *one = tabs_at(app->tabs, i);
                problems_clear_check(one->found);
                problems_set_server(one->found, NULL, 0, editor_document(one->ed));
            }
        }
    }
    apply_appearance(app);
    keys_settings_changed(app);
    apply_key_repeat(app);
    analyse_document(app);
    if (app->settings_domain && !settings_save(app->settings_domain, &settings))
        fprintf(stderr, "reml-ide: cannot save the settings\n");
    paint(app);
}

/* Shows the active tab's document. */
void show_document(app_state *app)
{
    watcher_set_file(app->watch, app->tab->file.path);
    editor_set_focused(app->tab->ed, app->focused && !app->tree_focus && !app->find_focus);
    keys_document_changed(app);
    for (size_t i = 0; i < tabs_count(app->tabs); ++i) editor_set_search(tabs_at(app->tabs, i)->ed, NULL, 0, 0);
    if (app->find_shown) {
        size_t length;
        unsigned flags;
        const char *needle = search_query(app->find, &length, &flags);
        editor_set_search(app->tab->ed, needle, length, flags);
        search_forget(app->find);
    }
    tree_show_current(app);
    editor_invalidate(app->tab->ed);
    if (app->ime) {
        ime_context_notify_text_changed(app->ime);
        ime_context_notify_layout_changed(app->ime);
    }
    hold_caret(app);
    analyse_document(app);
    paint(app);
}

/* Brings the shown document up to date with what other programs did to its file. */
static void sync_disk(app_state *app)
{
    if (!app->tab->file.path || editor_document(app->tab->ed)->composing) return;
    const disk_state state = disk_sync(&app->tab->disk, app->tab->ed, &app->tab->file, false);
    if (state == DISK_RELOADED) {
        say(app, "ほかのプログラムの変更を読み込みました（Ctrl+Z で戻せます）");
        if (app->ime) ime_context_notify_text_changed(app->ime);
        check_saved(app);
    } else if (state != app->tab->notice) {
        if (state == DISK_CONFLICT) say(app, "ディスクのファイルが変更されました。保存するときに確認します");
        else if (state == DISK_REMOVED) say(app, "ディスクのファイルが削除されました");
        else if (state == DISK_UNREADABLE) say(app, "ディスクのファイルを読み込めなくなりました");
    }
    app->tab->notice = state;
    paint(app);
}

/* Looks for changes on disk from time to time: nothing on Windows tells without
 * holding folders open. */
static void watch_due(void *context)
{
    app_state *app = context;
    platform_cancel(app->watch_timer);
    app->watch_timer = platform_after(0.5, watch_due, app);
    if (busy(app) || editor_document(focused_editor(app))->composing) return;
    bool file = false, folders = false;
    watcher_read(app->watch, &file, &folders);
    if (folders) tree_refresh(app);
    if (file) sync_disk(app);
}

bool activate(app_state *app, tab *which)
{
    if (which == app->tab) return true;
    end_composition(app);
    editor_set_focused(app->tab->ed, false);
    tabs_activate(app->tabs, which);
    app->tab = which;
    show_document(app);
    sync_disk(app); /* It may have changed while another tab was shown. */
    return true;
}

/* Closes the active tab without asking. One tab always remains. */
static void remove_tab(app_state *app)
{
    end_composition(app);
    if (tabs_count(app->tabs) == 1 && !new_tab(app)) return;
    tabs_close(app->tabs, app->tab);
    app->tab = tabs_active(app->tabs);
    show_document(app);
}

/* ---- The language server, and running the file. */

static bool is_reml_file(const app_state *app)
{
    const char *name = file_name(&app->tab->file);
    const size_t length = name ? strlen(name) : 0;
    return length > 5 && !strcmp(name + length - 5, ".reml");
}

static bool analysable(const app_state *app)
{
    return app->settings.analysis && is_reml_file(app) && doc_length(editor_document(app->tab->ed)) <= ANALYSIS_LIMIT;
}

bool is_reml(const app_state *app) { return !app->tab->file.path || is_reml_file(app); }

static bool is_file(const char *path)
{
    wchar_t *wide = path && *path ? win_wide(path) : NULL;
    const DWORD attributes = wide ? GetFileAttributesW(wide) : INVALID_FILE_ATTRIBUTES;
    free(wide);
    return attributes != INVALID_FILE_ATTRIBUTES && !(attributes & FILE_ATTRIBUTE_DIRECTORY);
}

/* The tools: REML_CLI and REML_LSP name them, else the settings, else they are
 * found on the path. */
static const char *tool_reml(const app_state *app)
{
    const char *path = getenv("REML_CLI");
    if (path && *path) return path;
    return is_file(app->settings.reml_path) ? app->settings.reml_path : "reml.exe";
}

static const char *tool_server(const app_state *app)
{
    const char *path = getenv("REML_LSP");
    if (path && *path) return path;
    return is_file(app->settings.frontend_path) ? app->settings.frontend_path : "reml_frontend.exe";
}

/* reml finds the frontend by these two variables, which are set for what the IDE starts. */
static void apply_tools(const app_state *app)
{
    static const char *const names[] = {"REML_FRONTEND", "REML_CLI_FRONTEND"};
    static bool captured, preset[2];
    if (!captured) {
        for (int i = 0; i < 2; ++i) preset[i] = getenv(names[i]) && *getenv(names[i]);
        captured = true;
    }
    const char *server = tool_server(app);
    for (int i = 0; i < 2; ++i) {
        if (preset[i]) continue;
        wchar_t *name = win_wide(names[i]);
        wchar_t *value = is_file(server) ? win_wide(server) : NULL;
        if (name) SetEnvironmentVariableW(name, value);
        free(name);
        free(value);
    }
}

static void send_text(app_state *app)
{
    size_t length;
    char *text = editor_copy_text(app->tab->ed, &length);
    if (text) lsp_change(app->server, text, length);
    free(text);
}

static void change_settled(void *context)
{
    app_state *app = context;
    platform_cancel(app->change_timer);
    app->change_timer = NULL;
    /* A composition ends in another change, which schedules again. */
    if (app->server && !editor_document(app->tab->ed)->composing && analysable(app)) send_text(app);
}

static void server_diagnostics(void *context, const lsp_diagnostic *list, size_t count)
{
    app_state *app = context;
    problems_set_server(app->tab->found, list, count, editor_document(app->tab->ed));
    paint(app);
}

static void server_completion(void *context, const lsp_item *items, size_t count)
{
    app_state *app = context;
    if (!app->suggest_waiting) return;
    app->suggest_waiting = false;
    completion_add(app->suggest, items, count);
    completion_update(app->suggest, editor_document(app->tab->ed), false);
    paint(app);
}

static void server_stopped(void *context, const char *reason)
{
    app_state *app = context;
    app->server_failed = true;
    app->suggest_waiting = false;
    fprintf(stderr, "reml-ide: %s\n", reason);
}

void say(app_state *app, const char *what)
{
    snprintf(app->note, sizeof(app->note), "%s", what);
    app->note_revision = editor_document(app->tab->ed)->revision;
}

static bool note_shown(const app_state *app)
{
    return app->note[0] && app->note_revision == editor_document(app->tab->ed)->revision;
}

static void status_text(app_state *app, char *out, size_t capacity)
{
    size_t used = keys_status(app, out, capacity);
    const char *text = note_shown(app) ? app->note : NULL;
    const size_t errors = problems_count(app->tab->found, true), warnings = problems_count(app->tab->found, false);
    if ((errors || warnings) && used < capacity)
        used += (size_t)snprintf(out + used, capacity - used, "%sエラー %zu・警告 %zu", used ? "    " : "",
                                 errors, warnings);
    if (!text) {
        const document *doc = editor_document(app->tab->ed);
        text = problems_on_line(app->tab->found, doc_line_of(doc, (size_t)doc->selection.cursor));
    }
    if (text && used < capacity) snprintf(out + used, capacity - used, "%s%s", used ? "    " : "", text);
}

#ifdef IDE_ACCESSIBILITY
void access_status(app_state *app, char *out, size_t capacity)
{
    out[0] = '\0';
    status_text(app, out, capacity);
}
#endif

void dismiss(app_state *app)
{
    app->suggest_waiting = false;
    completion_close(app->suggest);
}

/* A terminated copy of one line without its break, which the caller frees. */
static char *copy_line_at(const document *doc, size_t line, size_t *length)
{
    const size_t start = doc_line_start(doc, line);
    size_t end = doc_length(doc);
    if (doc_line_of(doc, end) > line) end = doc_line_start(doc, line + 1) - 1;
    char *text = malloc(end - start + 1);
    if (!text) return NULL;
    doc_visible_copy(doc, start, end, text);
    text[end - start] = '\0';
    *length = end - start;
    return text;
}

static void server_hover(void *context, const char *text)
{
    app_state *app = context;
    const document *doc = editor_document(app->tab->ed);
    if (doc->composing || doc->revision != app->hover_revision) return;
    if (!text) text = "この位置に型情報はありません";
    char line[sizeof(app->note)];
    size_t n = 0;
    for (; *text && n + 1 < sizeof(line); ++text) {
        if (*text == '`') continue;
        line[n++] = *text == '\n' || *text == '\r' ? ' ' : *text;
    }
    while (n && ((unsigned char)*text & 0xc0) == 0x80) { --n; --text; }
    line[n] = '\0';
    say(app, line);
    paint(app);
}

static void server_definition(void *context, const lsp_range *where)
{
    app_state *app = context;
    const document *doc = editor_document(app->tab->ed);
    if (doc->composing || doc->text_version != app->asked_version) return;
    if (!where) {
        say(app, "定義が見つかりません（同じファイルの中だけを探します）");
        paint(app);
        return;
    }
    size_t line = where->start.line, length = 0;
    const size_t last = doc_line_of(doc, doc_length(doc));
    if (line > last) line = last;
    char *text = copy_line_at(doc, line, &length);
    if (!text) return;
    /* The column is in UTF-16 units; the name itself is looked for in case it is off. */
    const size_t name_length = strlen(app->asked_name);
    size_t at = lsp_find_name(text, length, app->asked_name, name_length, where->start.character);
    size_t selected = name_length;
    if (at == SIZE_MAX) {
        at = lsp_byte_of(text, length, where->start.character);
        selected = 0;
    }
    free(text);
    app->tab->back = editor_get_view(app->tab->ed);
    app->tab->has_back = true;
    const size_t offset = doc_line_start(doc, line) + at;
    editor_select(app->tab->ed, offset, offset + selected);
    say(app, "定義へ移動しました（Alt+Left で戻ります）");
    edited(app);
}

static void server_formatting(void *context, const lsp_edit *edits, size_t count, bool answered)
{
    app_state *app = context;
    const document *doc = editor_document(app->tab->ed);
    if (doc->composing || doc->text_version != app->asked_version) {
        say(app, "本文が変わったため、整形しませんでした");
    } else if (!answered) {
        say(app, "整形できませんでした");
    } else if (!count) {
        say(app, "整形で変わる箇所はありません");
    } else {
        size_t length, formatted_length = 0;
        char *text = editor_copy_text(app->tab->ed, &length);
        char *formatted = text ? lsp_apply_edits(text, length, edits, count, &formatted_length) : NULL;
        const bool done = formatted && editor_reformat(app->tab->ed, formatted, formatted_length);
        const bool changed_text = editor_document(app->tab->ed)->text_version != app->asked_version;
        free(formatted);
        free(text);
        say(app, !done ? "整形できませんでした" : changed_text ? "整形しました" : "整形で変わる箇所はありません");
        edited(app);
        return;
    }
    paint(app);
}

/* Tells the server about the document now shown. */
static void analyse_document(app_state *app)
{
    if (app->tab->colors) highlight_set_enabled(app->tab->colors, is_reml_file(app));
    dismiss(app);
    problems_set_server(app->tab->found, NULL, 0, editor_document(app->tab->ed));
    platform_cancel(app->change_timer);
    app->change_timer = NULL;
    app->tab->seen_version = editor_document(app->tab->ed)->text_version;
    if (!analysable(app)) {
        lsp_close_document(app->server);
        return;
    }
    if (!app->server && !app->server_failed) {
        const char *const argv[] = {tool_server(app), "--lsp", "--stdio", NULL};
        const lsp_callbacks callbacks = {.diagnostics = server_diagnostics, .completion = server_completion,
            .definition = server_definition, .hover = server_hover, .formatting = server_formatting,
            .stopped = server_stopped, .context = app};
        int error = 0;
        app->server = lsp_start(argv, explorer_root(app->files), &callbacks, &error);
        if (!app->server) {
            app->server_failed = true;
            fprintf(stderr, "reml-ide: cannot start %s: %d\n", tool_server(app), error);
        }
    }
    if (!app->server) return;
    size_t length;
    char *text = editor_copy_text(app->tab->ed, &length);
    if (text) lsp_open(app->server, app->tab->file.path, text, length);
    free(text);
}

/* Sends edits to the server once typing pauses. */
static void schedule_analysis(app_state *app)
{
    const document *doc = editor_document(app->tab->ed);
    if (doc->composing || doc->text_version == app->tab->seen_version) return;
    app->tab->seen_version = doc->text_version;
    problems_clear_check(app->tab->found); /* It was about the saved text. */
    if (!app->server || !analysable(app)) return;
    platform_cancel(app->change_timer);
    app->change_timer = platform_after(CHANGE_DELAY, change_settled, app);
}

/* Opens the completion list and asks the server for more. */
static void suggest(app_state *app)
{
    end_composition(app);
    app->popup_first = 0;
    const document *doc = editor_document(app->tab->ed);
    if (!completion_begin(app->suggest, doc)) return;
    app->suggest_waiting = false;
    if (app->server && lsp_alive(app->server) && analysable(app)) {
        const size_t caret = (size_t)doc->selection.cursor, line = doc_line_of(doc, caret);
        const size_t start = doc_line_start(doc, line);
        char *text = malloc(caret - start + 1);
        if (text) {
            doc_visible_copy(doc, start, caret, text);
            const lsp_position position = {(uint32_t)line, lsp_character_of(text, caret - start)};
            free(text);
            platform_cancel(app->change_timer);
            app->change_timer = NULL;
            send_text(app);
            app->suggest_waiting = true;
            lsp_complete(app->server, position);
        }
    }
    completion_update(app->suggest, doc, app->suggest_waiting);
    paint(app);
}

static void accept_suggestion(app_state *app)
{
    app->suggest_waiting = false;
    completion_accept(app->suggest, app->tab->ed);
    edited(app);
}

/* Readies a request about the text as it is now. False, saying why, when the server cannot be asked. */
static bool ready_to_ask(app_state *app)
{
    end_composition(app);
    dismiss(app);
    if (!app->server || !lsp_alive(app->server) || !analysable(app)) {
        say(app, "言語サーバーは、保存した .reml のファイルで使えます");
        paint(app);
        return false;
    }
    if (app->change_timer) { /* Typing the server has not been told about. */
        platform_cancel(app->change_timer);
        app->change_timer = NULL;
        send_text(app);
    }
    app->asked_version = editor_document(app->tab->ed)->text_version;
    return true;
}

static void show_type_info(app_state *app)
{
    if (!ready_to_ask(app)) return;
    const document *doc = editor_document(app->tab->ed);
    const size_t caret = (size_t)doc->selection.cursor, line = doc_line_of(doc, caret);
    size_t length = 0;
    char *text = copy_line_at(doc, line, &length);
    if (!text) return;
    app->hover_revision = doc->revision;
    const size_t offset = caret - doc_line_start(doc, line);
    lsp_hover(app->server, (lsp_position){(uint32_t)line, lsp_character_of(text, offset < length ? offset : length)});
    free(text);
}

static void go_to_definition(app_state *app)
{
    if (!ready_to_ask(app)) return;
    const document *doc = editor_document(app->tab->ed);
    const size_t caret = (size_t)doc->selection.cursor, line = doc_line_of(doc, caret);
    const size_t offset = caret - doc_line_start(doc, line);
    size_t length = 0, start, end;
    char *text = copy_line_at(doc, line, &length);
    if (!text) return;
    if (lsp_name_at(text, length, offset, &start, &end) && end - start < sizeof(app->asked_name)) {
        memcpy(app->asked_name, text + start, end - start);
        app->asked_name[end - start] = '\0';
        say(app, "定義を探しています…");
        lsp_define(app->server, (lsp_position){(uint32_t)line, lsp_character_of(text, offset)});
    } else {
        say(app, "英数字の名前の上で実行してください");
    }
    free(text);
    paint(app);
}

static void go_back(app_state *app)
{
    if (!app->tab->has_back) return;
    end_composition(app);
    dismiss(app);
    app->tab->has_back = false;
    editor_set_view(app->tab->ed, app->tab->back);
    app->note[0] = '\0';
    edited(app);
}

static void format_document(app_state *app)
{
    if (!ready_to_ask(app)) return;
    say(app, "整形しています…");
    lsp_format(app->server, INDENT_WIDTH);
    paint(app);
}

/* Where the completion list goes: under the caret, or over it without room. */
static uisurface_rect popup_area(app_state *app, uisurface_rect within)
{
    const uisurface_rect none = {0};
    const size_t count = completion_count(app->suggest);
    double x, y, line;
    if (!count || !editor_caret_rect(app->tab->ed, &x, &y, &line)) return none;
    const double row = rows_height(app->list_painter);
    size_t shown = count < POPUP_ROWS ? count : POPUP_ROWS;
    const double below = within.y + within.height - (y + line), above = y - within.y;
    const bool down = below >= (double)shown * row || below >= above;
    const size_t fits = (size_t)((down ? below : above) / row);
    if (shown > fits) shown = fits;
    if (!shown) return none;
    const double width = POPUP_WIDTH < within.width ? POPUP_WIDTH : within.width;
    if (x + width > within.x + within.width) x = within.x + within.width - width;
    if (x < within.x) x = within.x;
    const double height = (double)shown * row;
    return (uisurface_rect){(double)(long)x, (double)(long)(down ? y + line : y - height), width, height};
}

static void paint_popup(app_state *app)
{
    const double row = rows_height(app->list_painter);
    const size_t shown = (size_t)(app->popup.height / row + 0.5), selected = completion_selected(app->suggest);
    if (selected < app->popup_first) app->popup_first = selected;
    if (selected >= app->popup_first + shown) app->popup_first = selected + 1 - shown;
    if (app->popup_first + shown > completion_count(app->suggest)) {
        app->popup_first = completion_count(app->suggest) - shown;
    }
    row_item items[POPUP_ROWS];
    for (size_t i = 0; i < shown; ++i) {
        const size_t index = app->popup_first + i;
        items[i] = (row_item){.text = completion_label(app->suggest, index),
                              .note = completion_source(app->suggest, index), .color = app->theme->foreground,
                              .background = index == selected ? app->theme->popup_selected : 0};
    }
    rows_paint(app->list_painter, app->surface, app->popup, 0, items, shown, app->theme->popup);
}

/* ---- Type errors, which the language server does not report: `reml check` on the saved file. */

static void checker_output(void *context, const char *bytes, size_t length)
{
    app_state *app = context;
    char *grown = realloc(app->checker_output, app->checker_length + 3 * length + 257);
    if (!grown) return;
    app->checker_output = grown;
    app->checker_length += output_filter_feed(&app->checker_filter, bytes, length, grown + app->checker_length);
    grown[app->checker_length] = '\0';
}

static void checker_done(void *context, pb_status status)
{
    app_state *app = context;
    (void)status;
    /* The result is about the text that was saved. */
    if (app->checker_output && app->checker_version == editor_document(app->tab->ed)->text_version) {
        problems_set_check(app->tab->found, app->checker_output, app->tab->file.path, editor_document(app->tab->ed));
        paint(app);
    }
}

static void check_saved(app_state *app)
{
    task_destroy(app->checker);
    app->checker = NULL;
    app->checker_length = 0;
    app->checker_filter = (output_filter){0};
    if (app->checker_output) app->checker_output[0] = '\0';
    problems_clear_check(app->tab->found);
    if (!analysable(app) || !app->tab->file.path) return;
    const char *const argv[] = {tool_reml(app), "check", "--output", "human", app->tab->file.path, NULL};
    const task_callbacks callbacks = {checker_output, checker_done, app};
    app->checker_version = editor_document(app->tab->ed)->text_version;
    app->checker = task_start(argv, explorer_root(app->files), &callbacks, NULL);
}

static void panel_write(app_state *app, const char *text)
{
    editor_append(app->panel, text, strlen(text));
}

static void job_output(void *context, const char *bytes, size_t length)
{
    app_state *app = context;
    char *text = malloc(3 * length + 256);
    if (!text) return;
    const size_t size = output_filter_feed(&app->filter, bytes, length, text);
    if (size) editor_append(app->panel, text, size);
    free(text);
    paint(app);
}

static void job_done(void *context, pb_status status)
{
    app_state *app = context;
    char summary[128];
    snprintf(summary, sizeof(summary), "%s[%s %d、%.1f 秒]\n", app->filter.column ? "\n" : "",
             status.signaled ? "停止" : "終了コード", status.code,
             (double)(GetTickCount64() - app->job_started) / 1000);
    panel_write(app, summary);
    paint(app);
}

/* Runs or checks the shown file, with its output in the panel. */
static void start_job(app_state *app, bool check)
{
    if (!app->tab->file.path) return;
    task_destroy(app->job);
    app->job = NULL;
    app->filter = (output_filter){0};
    app->panel_shown = true;
    editor_load(app->panel, "", 0);
    editor_invalidate(app->panel);

    const char *tool = tool_reml(app);
    const char *const run[] = {tool, "run", "--engine", "mir", app->tab->file.path, NULL};
    const char *const verify[] = {tool, "check", "--output", "human", app->tab->file.path, NULL};
    char heading[PATH_MAX + 64];
    snprintf(heading, sizeof(heading), "$ reml %s %s\n", check ? "check" : "run --engine mir",
             file_name(&app->tab->file));
    panel_write(app, heading);

    char directory[PATH_MAX];
    snprintf(directory, sizeof(directory), "%.*s", (int)(file_name(&app->tab->file) - app->tab->file.path),
             app->tab->file.path);
    apply_tools(app);
    const task_callbacks callbacks = {job_output, job_done, app};
    int error = 0;
    app->job_started = GetTickCount64();
    app->job = task_start(check ? verify : run, directory, &callbacks, &error);
    if (!app->job) {
        char message[PATH_MAX + 256];
        snprintf(message, sizeof(message),
                 "reml を起動できません（エラー %d）: %s\n環境変数 REML_CLI で実行ファイルを指定できます。\n", error, tool);
        panel_write(app, message);
    }
    paint(app);
}

/* ---- Files: asking, opening, saving and leaving. */

/* Questions run the system's message loop, so a close that comes meanwhile waits. */
long ask(app_state *app, const char *title, const char *detail, const char *const *buttons, size_t count)
{
    if (app->answer >= 0) return (size_t)app->answer < count ? app->answer : -1;
    ++app->asking;
    const long choice = platform_alert(title, detail, buttons, count);
    --app->asking;
    return choice;
}

static void report_failure(app_state *app, const char *what, file_status status)
{
    const char *reason = status == FILE_NOT_TEXT ? "UTF-8 のテキストファイルではありません。" :
        status == FILE_TOO_LARGE ? "ファイルが大きすぎます（上限 256 MB）。" :
        status == FILE_NO_MEMORY ? "メモリが足りません。" : strerror(app->tab->file.error);
    static const char *const buttons[] = {"OK"};
    ask(app, what, reason, buttons, 1);
}

static void show_dialog(app_state *app, filedialogbridge_kind kind, next_action after);
static void ask_to_quit(void *context);
static void start_job(app_state *app, bool check);

/* What follows once the document is settled. */
static void continue_with(app_state *app, next_action after)
{
    if (after == THEN_QUIT) platform_enqueue(ask_to_quit, app); /* The other tabs are next. */
    else if (after == THEN_CLOSE_TAB) remove_tab(app);
    else if (after == THEN_RUN || after == THEN_CHECK) start_job(app, after == THEN_CHECK);
    else if (after == THEN_OPEN) show_dialog(app, FILEDIALOGBRIDGE_OPEN, THEN_NOTHING);
}

/* Writes to the current path. Returns true once the document is on disk. A
 * document without a path opens the save dialog and returns false. */
static bool save(app_state *app, next_action after)
{
    end_composition(app);
    if (!app->tab->file.path) {
        show_dialog(app, FILEDIALOGBRIDGE_SAVE, after);
        return false;
    }
    size_t length;
    char *text = editor_copy_text(app->tab->ed, &length);
    file_status status = text ? file_save(&app->tab->file, text, length, false) : FILE_NO_MEMORY;
    if (status == FILE_CHANGED_ON_DISK) {
        const bool removed = !fileops_exists(app->tab->file.path);
        const char *const buttons[] = {"キャンセル", removed ? "保存し直す" : "上書き"};
        if (ask(app, removed ? "ディスク上のファイルは削除されています" : "ディスク上のファイルが変更されています",
                removed ? "保存すると、同じ場所にファイルを作り直します。"
                        : "このまま保存すると、外部で加えた変更は失われます。", buttons, 2) != 1) {
            free(text);
            return false;
        }
        status = file_save(&app->tab->file, text, length, true);
    }
    free(text);
    if (status != FILE_OK) {
        report_failure(app, "保存できません", status);
        return false;
    }
    editor_mark_saved(app->tab->ed);
    check_saved(app);
    paint(app);
    return true;
}

/* Asks about unsaved changes. True when the document may be left behind. Saving
 * an untitled document continues from the save dialog with the given action. */
static bool settle(app_state *app, next_action after)
{
    if (!editor_modified(app->tab->ed)) return true;
    static const char *const buttons[] = {"保存", "キャンセル", "保存しない"};
    char message[PATH_MAX + 64];
    snprintf(message, sizeof(message), "「%s」の変更を保存しますか？", file_name(&app->tab->file) ? file_name(&app->tab->file) : "無題");
    const long choice = ask(app, message, "保存しない場合、変更は失われます。", buttons, 3);
    if (choice == 0) return save(app, after);
    if (choice == 2) app->tab->discard = true; /* Not asked about again while quitting. */
    return choice == 2;
}

/* Settles every tab with unsaved changes, showing each. False when one is kept. */
static bool settle_all(app_state *app)
{
    for (size_t i = 0; i < tabs_count(app->tabs); ++i) {
        tab *one = tabs_at(app->tabs, i);
        if (!editor_modified(one->ed) || one->discard) continue;
        activate(app, one);
        if (!settle(app, THEN_QUIT)) return false;
    }
    return true;
}

void close_tab(app_state *app, tab *which)
{
    if (which != app->tab && !editor_modified(which->ed)) {
        tabs_close(app->tabs, which);
        paint(app);
        return;
    }
    tab *shown = app->tab;
    activate(app, which);
    if (!settle(app, THEN_CLOSE_TAB)) {
        return; /* The tab stays, and stays shown. */
    }
    remove_tab(app);
    if (shown != which) activate(app, shown);
}

void open_path(app_state *app, const char *path)
{
    if (fileops_is_folder(path)) {
        tree_open_folder(app, path);
        return;
    }
    char resolved[PATH_MAX];
    tab *open = win_resolve(path, resolved) ? tabs_find(app->tabs, resolved) : NULL;
    if (open) {
        activate(app, open);
        return;
    }
    char *text;
    size_t length;
    ide_file file = {0};
    const file_status status = file_load(&file, path, &text, &length);
    if (status != FILE_OK) {
        app->tab->file.error = file.error;
        report_failure(app, "ファイルを開けません", status);
        return;
    }
    end_composition(app);
    const bool reuse = tab_blank(app->tab);
    tab *target = reuse ? app->tab : new_tab(app);
    if (!target || !editor_load(target->ed, text, length)) {
        file_close(&file);
        if (target && !reuse) tabs_close(app->tabs, target);
        report_failure(app, "ファイルを開けません", FILE_NO_MEMORY);
    } else {
        file_close(&target->file);
        target->file = file;
        editor_mark_saved(target->ed);
        if (reuse) show_document(app);
        else activate(app, target);
        check_saved(app); /* The check reads the disk. */
    }
    free(text);
}

static void dialog_done(filedialogbridge_request *request, const filedialogbridge_result *result, void *context)
{
    app_state *app = context;
    const next_action after = (next_action)app->after_dialog;
    app->dialog = NULL;
    app->after_dialog = THEN_NOTHING;
    if (result->status == FILEDIALOGBRIDGE_FAILED) {
        static const char *const buttons[] = {"OK"};
        ask(app, "ダイアログを表示できません", filedialogbridge_error_message(result->error), buttons, 1);
    }
    const bool selected = result->status == FILEDIALOGBRIDGE_SELECTED && result->path_count;
    char *path = selected ? strdup(result->paths[0]) : NULL;
    filedialogbridge_destroy(request);
    if (path) {
        for (char *at = path; *at; ++at) {
            if (*at == '\\') *at = '/';
        }
        if (app->dialog_kind == FILEDIALOGBRIDGE_OPEN_FOLDER) {
            tree_open_folder(app, path);
        } else if (app->dialog_kind == FILEDIALOGBRIDGE_SAVE) {
            end_composition(app);
            size_t length;
            char *text = editor_copy_text(app->tab->ed, &length);
            const file_status status = text ? file_save_as(&app->tab->file, path, text, length) : FILE_NO_MEMORY;
            free(text);
            if (status != FILE_OK) {
                report_failure(app, "保存できません", status);
            } else {
                editor_mark_saved(app->tab->ed);
                watcher_set_file(app->watch, app->tab->file.path);
                tree_refresh(app);
                analyse_document(app); /* It has a name now. */
                check_saved(app);
                paint(app);
                continue_with(app, after);
            }
        } else {
            open_path(app, path);
        }
        free(path);
    }
}

static void show_dialog(app_state *app, filedialogbridge_kind kind, next_action after)
{
    if (app->dialog) return;
    const char *name = file_name(&app->tab->file);
    char directory[PATH_MAX] = "";
    if (name) { /* Start where the current file is. */
        snprintf(directory, sizeof(directory), "%.*s", (int)(name - app->tab->file.path), app->tab->file.path);
        for (char *at = directory; *at; ++at) {
            if (*at == '/') *at = '\\';
        }
    }
    const filedialogbridge_options options = {
        .kind = kind, .initial_directory = name ? directory : NULL,
        .default_filename = kind == FILEDIALOGBRIDGE_SAVE ? (name ? name : "main.reml") : NULL};
    app->after_dialog = after;
    app->dialog_kind = kind;
    if (filedialogbridge_windows_start(wh_win32_window(app->window), &options, dialog_done, app,
                                       &app->dialog) != FILEDIALOGBRIDGE_OK) {
        app->after_dialog = THEN_NOTHING;
        app->dialog = NULL;
    }
}

void save_current(app_state *app, bool as)
{
    if (as) show_dialog(app, FILEDIALOGBRIDGE_SAVE, THEN_NOTHING);
    else save(app, THEN_NOTHING);
}

/* Takes what is on disk in place of the text, which undo brings back. */
void reload_current(app_state *app)
{
    if (!app->tab->file.path) return;
    end_composition(app);
    const disk_state state = disk_sync(&app->tab->disk, app->tab->ed, &app->tab->file, true);
    if (state == DISK_REMOVED) say(app, "ディスクにファイルがありません");
    else if (state == DISK_UNREADABLE) say(app, "ディスクのファイルを読み込めません");
    else say(app, "ディスクから読み直しました（Ctrl+Z で戻せます）");
    app->tab->notice = state;
    check_saved(app);
    edited(app);
}

void check_current(app_state *app) { check_saved(app); }

/* Where the window is, kept for the next start. */
static void keep_window(const app_state *app)
{
    WINDOWPLACEMENT at = {.length = sizeof(at)};
    if (!app->settings_domain || !app->window || !GetWindowPlacement(wh_win32_window(app->window), &at)) return;
    const RECT r = at.rcNormalPosition;
    char text[96];
    snprintf(text, sizeof(text), "%ld %ld %ld %ld %d", r.left, r.top, r.right, r.bottom, at.showCmd == SW_SHOWMAXIMIZED);
    platform_setting_set(app->settings_domain, "window", text);
}

static void restore_window(const app_state *app)
{
    char *text = app->settings_domain ? platform_setting_get(app->settings_domain, "window") : NULL;
    long left, top, right, bottom;
    int maximized = 0;
    if (text && sscanf(text, "%ld %ld %ld %ld %d", &left, &top, &right, &bottom, &maximized) == 5 &&
        right - left >= 200 && bottom - top >= 150) {
        /* The system moves a placement that is off every screen back onto one. */
        WINDOWPLACEMENT at = {.length = sizeof(at), .showCmd = maximized ? SW_SHOWMAXIMIZED : SW_SHOWNORMAL,
                              .rcNormalPosition = {left, top, right, bottom}};
        SetWindowPlacement(wh_win32_window(app->window), &at);
    }
    free(text);
}

static void ask_to_quit(void *context)
{
    app_state *app = context;
    if (app->asking || app->dialog || !settle_all(app)) return;
    if (app->keep) {
        platform_cancel(app->keep_timer);
        app->keep_timer = NULL;
        session_write(app->keep, app->tabs, app->tab, explorer_root(app->files), true); /* Without what was not to be saved. */
    }
    keep_window(app);
    platform_quit();
}

static bool on_command(void *context, wh_command command, bool extend);

static bool on_key(void *context, const wh_key *key)
{
    app_state *app = context;
    if (app->asking || app->dialog) return false;
    if (keys_handle(app, key)) {
        /* The character the key would also type was taken with it. */
        MSG waiting;
        const HWND window = wh_win32_window(app->window);
        while (PeekMessageW(&waiting, window, WM_CHAR, WM_DEADCHAR, PM_REMOVE)) {}
        while (PeekMessageW(&waiting, window, WM_SYSCHAR, WM_SYSDEADCHAR, PM_REMOVE)) {}
        return true;
    }
    return app_key(app, key->modifiers, key->native_code);
}

/* The application's own shortcuts, which menus also use. */
bool app_key(app_state *app, unsigned modifiers, unsigned vk)
{
    const wh_key pressed = {.native_code = (uint16_t)vk, .modifiers = modifiers, .characters = ""};
    const wh_key *key = &pressed;
    if (app->box.mode != BOX_NONE) return false; /* The field takes the commands. */
    if (app->tree_focus && tree_on_key(app, key)) return true;
    const bool idle = !editor_document(app->tab->ed)->composing;
    if (commands_key(app, key)) return true;
    if (idle && !key->modifiers && key->native_code == VK_F1) {
        show_type_info(app);
        return true;
    }
    if (idle && !key->modifiers && key->native_code == VK_F12) {
        go_to_definition(app);
        return true;
    }
    if (idle && key->modifiers == (WH_MOD_ALT | WH_MOD_SHIFT) && key->native_code == 'F') {
        format_document(app);
        return true;
    }
    if (idle && key->modifiers == WH_MOD_ALT && key->native_code == VK_LEFT && app->tab->has_back) {
        go_back(app);
        return true;
    }
    if (key->native_code == VK_F5 || key->native_code == VK_F6) {
        if (key->modifiers & WH_MOD_CONTROL) return false;
        if (key->native_code == VK_F5 && (key->modifiers & WH_MOD_SHIFT)) {
            task_stop(app->job);
        } else if (app->tab->file.path || editor_modified(app->tab->ed)) {
            const next_action what = key->native_code == VK_F6 ? THEN_CHECK : THEN_RUN;
            /* The file is saved first; one without a name asks for one, and goes on afterwards. */
            if (!editor_modified(app->tab->ed) || save(app, what)) start_job(app, what == THEN_CHECK);
        }
        return true;
    }
    if (!(key->modifiers & WH_MOD_CONTROL) || (key->modifiers & WH_MOD_ALT)) return false;
    if (key->native_code == 'S') {
        if (key->modifiers & WH_MOD_SHIFT) show_dialog(app, FILEDIALOGBRIDGE_SAVE, THEN_NOTHING);
        else save(app, THEN_NOTHING);
    } else if (key->native_code == 'O') {
        show_dialog(app, (key->modifiers & WH_MOD_SHIFT) ? FILEDIALOGBRIDGE_OPEN_FOLDER : FILEDIALOGBRIDGE_OPEN,
                    THEN_NOTHING);
    } else if (key->native_code == 'B') {
        if (!explorer_root(app->files)) {
            show_dialog(app, FILEDIALOGBRIDGE_OPEN_FOLDER, THEN_NOTHING);
        } else {
            app->tree_shown = !app->tree_shown;
            if (!app->tree_shown) tree_focus_set(app, false);
            relayout(app);
        }
    } else if (key->native_code == 'E' && (key->modifiers & WH_MOD_SHIFT)) {
        if (explorer_root(app->files)) {
            app->tree_shown = true;
            tree_focus_set(app, true);
            const wh_key home = {.native_code = VK_HOME};
            if (!app->tree_sel) tree_on_key(app, &home);
            relayout(app);
        }
    } else if (key->native_code == 'P' && !(key->modifiers & WH_MOD_SHIFT)) {
        box_open_files(app);
    } else if (key->native_code == 'F' && (key->modifiers & WH_MOD_SHIFT)) {
        box_open_text(app);
    } else if (key->native_code == 'N') {
        tree_new(app, (key->modifiers & WH_MOD_SHIFT) ? NAME_NEW_FOLDER : NAME_NEW_FILE);
    } else if (key->native_code == 'T') {
        tab *added = new_tab(app);
        if (added) activate(app, added);
    } else if (key->native_code == 'W') {
        close_tab(app, app->tab);
    } else if (key->native_code == 'J') {
        app->panel_shown = !app->panel_shown;
        paint(app);
    } else if (key->native_code == VK_TAB) {
        activate(app, tabs_next(app->tabs, (key->modifiers & WH_MOD_SHIFT) ? -1 : 1));
    } else if ((key->native_code == VK_SPACE || key->native_code == 'I') && idle && !(key->modifiers & WH_MOD_SHIFT)) {
        suggest(app);
    } else {
        return false;
    }
    return true;
}

bool app_command(app_state *app, wh_command command)
{
    return on_command(app, command, false);
}

static bool on_command(void *context, wh_command command, bool extend)
{
    app_state *app = context;
    if (app->box.mode != BOX_NONE) return box_command(app, command, extend);
    if (app->tree_focus) return tree_command(app, command);
    if (app->find_focus) return find_command(app, command, extend);
    if (command == WH_COMMAND_CANCEL && app->find_shown && !completion_open(app->suggest) &&
        !editor_document(app->tab->ed)->composing) {
        find_close(app);
        paint(app);
        return true;
    }
    if (command == WH_COMMAND_CANCEL && editor_document(app->tab->ed)->composing) {
        ime_context_reset(app->ime);
        return true;
    }
    if (command == WH_COMMAND_CANCEL && completion_open(app->suggest)) {
        dismiss(app);
        paint(app);
        return true;
    }
    end_composition(app);
    if (completion_count(app->suggest)) {
        if (command == WH_COMMAND_MOVE_UP || command == WH_COMMAND_MOVE_DOWN) {
            completion_move(app->suggest, command == WH_COMMAND_MOVE_UP ? -1 : 1);
            paint(app);
            return true;
        }
        if (command == WH_COMMAND_NEWLINE || command == WH_COMMAND_TAB) {
            accept_suggestion(app);
            return true;
        }
    }
    /* Deleting narrows the list; anything else leaves it. */
    if (command != WH_COMMAND_DELETE_BACKWARD) dismiss(app);
    switch (command) {
    case WH_COMMAND_COPY:
    case WH_COMMAND_CUT: {
        char *text = editor_copy_selection(app->tab->ed);
        if (text) platform_clipboard_write(text);
        free(text);
        if (command == WH_COMMAND_CUT) editor_delete_selection(app->tab->ed);
        break;
    }
    case WH_COMMAND_PASTE: {
        char *text = platform_clipboard_read();
        if (text) editor_paste(app->tab->ed, text);
        free(text);
        break;
    }
    case WH_COMMAND_UNDO: editor_undo(app->tab->ed); break;
    case WH_COMMAND_REDO: editor_redo(app->tab->ed); break;
    default:
        if (!editor_command(app->tab->ed, command, extend)) return false;
    }
    if (completion_open(app->suggest))
        completion_update(app->suggest, editor_document(app->tab->ed), app->suggest_waiting);
    text_changed(app);
    hold_caret(app);
    paint(app);
    return true;
}

/* The pointer in the tab bar: choosing, closing and reordering tabs. */
static void tab_pointer(app_state *app, const wh_pointer *pointer)
{
    if (pointer->kind == WH_POINTER_UP) {
        app->dragged = NULL;
        app->reordering = false;
        paint(app);
        return;
    }
    if (pointer->kind == WH_POINTER_DOWN) {
        end_composition(app);
        bool close;
        tab *hit = tabs_hit(app->tabs, pointer->x, &close);
        if (hit && close) {
            close_tab(app, hit);
        } else if (hit && activate(app, hit)) {
            app->dragged = hit;
            app->drag_from = pointer->x;
            app->reordering = false;
            app->grabbed = pointer->x + tabs_offset(app->tabs) - hit->x;
        }
        paint(app);
        return;
    }
    if (!app->dragged || (!app->reordering && fabs(pointer->x - app->drag_from) < 4)) return;
    app->reordering = true;
    const double width = uisurface_get_metrics(app->surface).width - app->left;
    if (pointer->x < 0) tabs_scroll(app->tabs, pointer->x);
    else if (pointer->x > width) tabs_scroll(app->tabs, pointer->x - width);
    tabs_drag(app->tabs, app->dragged, pointer->x + tabs_offset(app->tabs) - app->grabbed);
    paint(app);
}

/* An edge follows the pointer. A press on the status line that does not move is
 * a click, which goes to the next problem. */
static void drag_split(app_state *app, const wh_pointer *pointer)
{
    const bool tree = app->split == SPLIT_TREE;
    const double at = tree ? pointer->x : pointer->y;
    if (pointer->kind == WH_POINTER_DRAG) {
        if (!app->split_moved && fabs(at - app->split_from) < 3) return;
        app->split_moved = true;
        if (tree) app->tree_wanted = between(at, MIN_TREE, uisurface_get_metrics(app->surface).width - MIN_EDITOR_WIDTH);
        else if (app->panel_shown) {
            const double wanted = uisurface_get_metrics(app->surface).height - at - app->strip_height / 2;
            app->panel_wanted = wanted < MIN_PANEL ? MIN_PANEL : wanted;
        }
        relayout(app);
    } else if (pointer->kind == WH_POINTER_UP) {
        if (!app->split_moved && !tree && app->strip_height > 0) next_problem(app);
        else if (app->split_moved && app->settings_domain)
            settings_save_length(app->settings_domain, tree ? "tree_width" : "panel_height",
                                 tree ? app->tree_wanted : app->panel_wanted);
        app->split = SPLIT_NONE;
        paint(app);
    }
}

/* A click on an output line that names a place in an open file goes there. */
static void follow_output(app_state *app)
{
    const document *doc = editor_document(app->panel);
    if (doc->selection.anchor != doc->selection.cursor) return; /* Selecting, not clicking. */
    size_t length, row, column;
    char *line = copy_line_at(doc, doc_line_of(doc, (size_t)doc->selection.cursor), &length);
    char path[PATH_MAX], resolved[PATH_MAX];
    tab *named = line && output_location(line, path, sizeof(path), &row, &column) && win_resolve(path, resolved)
                     ? tabs_find(app->tabs, resolved) : NULL;
    if (named && activate(app, named)) {
        editor_go_to(app->tab->ed, row, column);
        edited(app);
    }
    free(line);
}

static void on_pointer(void *context, const wh_pointer *received)
{
    app_state *app = context;
    wh_pointer counted = *received;
    const wh_pointer *pointer = &counted;
    if (counted.kind == WH_POINTER_DOWN && counted.button == WH_BUTTON_PRIMARY) {
        const ULONGLONG now = GetTickCount64();
        const bool again = now - app->clicked_at <= GetDoubleClickTime() && fabs(counted.x - app->clicked_x) < 4 &&
                           fabs(counted.y - app->clicked_y) < 4;
        app->clicks = again ? app->clicks % 3 + 1 : 1;
        app->clicked_at = now;
        app->clicked_x = counted.x;
        app->clicked_y = counted.y;
    }
    if (counted.button == WH_BUTTON_PRIMARY) counted.click_count = app->clicks ? app->clicks : 1;
    if (counted.button == WH_BUTTON_SECONDARY) {
        if (counted.kind == WH_POINTER_UP) context_menu(app, pointer);
        return;
    }
    if (app->box.mode != BOX_NONE) {
        box_pointer(app, pointer);
        return;
    }
    if (app->split != SPLIT_NONE) {
        drag_split(app, pointer);
        return;
    }
    if (pointer->kind == WH_POINTER_DOWN) {
        const bool on_tree_edge = app->left > 0 && pointer->x >= app->left - 1 && pointer->x <= app->left + EDGE;
        const bool on_strip = app->strip_height > 0 && pointer->x >= app->left && pointer->y >= app->strip_top &&
                              pointer->y < app->strip_top + app->strip_height;
        const bool on_panel_edge = app->panel_shown && !app->strip_height && pointer->x >= app->left &&
                                   fabs(pointer->y - app->panel_top) <= EDGE;
        if (on_tree_edge || on_strip || on_panel_edge) {
            app->split = on_tree_edge ? SPLIT_TREE : SPLIT_PANEL;
            app->split_moved = false;
            app->split_from = on_tree_edge ? pointer->x : pointer->y;
            return;
        }
        app->tree_press = pointer->x < app->left;
    }
    if (app->tree_press) {
        tree_pointer(app, pointer);
        return;
    }
    if (pointer->kind == WH_POINTER_DOWN && app->tree_focus) tree_focus_set(app, false);
    const bool in_find = app->find_shown && pointer->x >= app->find_area.x && pointer->y >= app->find_area.y &&
                         pointer->y < app->find_area.y + app->find_area.height;
    if (pointer->kind == WH_POINTER_DOWN) {
        app->find_press = in_find;
        if (!in_find && app->find_focus && pointer->y >= tab_bar_height(app)) {
            end_composition(app);
            app->find_focus = 0;
            focus_changed(app);
        }
    }
    if (app->find_press) {
        find_pointer(app, pointer);
        return;
    }
    if (app->dragged || (pointer->kind == WH_POINTER_DOWN && pointer->y < tab_bar_height(app))) {
        wh_pointer in_bar = *pointer;
        in_bar.x -= app->left;
        tab_pointer(app, &in_bar);
        return;
    }
    if (pointer->kind == WH_POINTER_DOWN) {
        app->panel_pointer = app->panel_shown && pointer->y >= app->panel_top;
    }
    if (app->panel_pointer) {
        editor_pointer(app->panel, pointer);
        if (pointer->kind == WH_POINTER_UP) follow_output(app);
        paint(app);
        return;
    }
    if (pointer->kind == WH_POINTER_DOWN && completion_open(app->suggest)) {
        const uisurface_rect at = app->popup;
        if (at.width > 0 && pointer->x >= at.x && pointer->x < at.x + at.width && pointer->y >= at.y &&
            pointer->y < at.y + at.height) {
            completion_select(app->suggest,
                              app->popup_first + (size_t)((pointer->y - at.y) / rows_height(app->list_painter)));
            accept_suggestion(app);
            return;
        }
        dismiss(app);
    }
    if (pointer->kind == WH_POINTER_DOWN) end_composition(app);
    editor_pointer(app->tab->ed, pointer);
    if (pointer->kind == WH_POINTER_DOWN) hold_caret(app);
    if (pointer->kind == WH_POINTER_UP && pointer->modifiers == WH_MOD_CONTROL) go_to_definition(app);
    paint(app);
    if (app->ime) ime_context_notify_layout_changed(app->ime);
}

static void on_scroll(void *context, const wh_scroll *scroll)
{
    app_state *app = context;
    if (app->box.mode != BOX_NONE && scroll->x >= app->box.area.x && scroll->x < app->box.area.x + app->box.area.width &&
        scroll->y >= app->box.area.y && scroll->y < app->box.area.y + app->box.area.height) {
        box_wheel(app, scroll);
        return;
    }
    if (scroll->x < app->left) {
        tree_wheel(app, scroll);
        return;
    }
    if (scroll->y < tab_bar_height(app)) {
        const double delta = scroll->delta_x ? scroll->delta_x : scroll->delta_y;
        tabs_scroll(app->tabs, -delta * (scroll->precise ? 1 : 40));
        paint(app);
        return;
    }
    if (app->panel_shown && scroll->y >= app->panel_top) {
        editor_scroll(app->panel, scroll);
        paint(app);
        return;
    }
    if (completion_open(app->suggest)) {
        const uisurface_rect at = app->popup;
        if (at.width > 0 && scroll->x >= at.x && scroll->x < at.x + at.width && scroll->y >= at.y &&
            scroll->y < at.y + at.height) {
            if (scroll->delta_y) completion_move(app->suggest, scroll->delta_y > 0 ? -1 : 1);
            paint(app);
            return;
        }
    }
    editor_scroll(app->tab->ed, scroll);
    paint(app);
    if (app->ime) ime_context_notify_layout_changed(app->ime);
}

static void on_focus(void *context, bool focused)
{
    app_state *app = context;
    app->focused = focused;
    if (!focused) {
        tree_drag_end(app);
        app->split = SPLIT_NONE;
    }
    focus_changed(app);
}

static const struct { const char *name; WORD key; } named_keys[] = {
    {"back", VK_BACK}, {"enter", VK_RETURN}, {"left", VK_LEFT}, {"right", VK_RIGHT}, {"up", VK_UP},
    {"down", VK_DOWN}, {"home", VK_HOME}, {"end", VK_END}, {"delete", VK_DELETE}, {"tab", VK_TAB}, {"f2", VK_F2}, {"escape", VK_ESCAPE},
    {"space", VK_SPACE}, {"f3", VK_F3}, {"f8", VK_F8}};

static void press(HWND window, WORD key)
{
    const LPARAM scan = (LPARAM)MapVirtualKeyW(key, MAPVK_VK_TO_VSC) << 16;
    const LPARAM extended = (key >= VK_PRIOR && key <= VK_DOWN) || key == VK_DELETE ? 1 << 24 : 0;
    SendMessageW(window, WM_KEYDOWN, key, 1 | scan | extended);
    SendMessageW(window, WM_KEYUP, key, 1 | scan | extended | (LPARAM)3 << 30);
}

static void run_step(void *context);

static void release_held(void *context)
{
    app_state *app = context;
    SendMessageW(wh_win32_window(app->window), WM_KEYUP, (WPARAM)app->held_key, 1 | (LPARAM)3 << 30);
    platform_after(0.15, run_step, app);
}

/* One step of the script, sent into the window's message queue. */
static void run_step(void *context)
{
    app_state *app = context;
    if (step_next >= step_count) return;
    const step *at = &steps[step_next++];
    const HWND window = wh_win32_window(app->window);
    switch (at->kind) {
    case STEP_TYPE: {
        wchar_t *wide = win_wide(at->text);
        for (size_t i = 0; wide && wide[i]; ++i) SendMessageW(window, WM_CHAR, wide[i], 1);
        free(wide);
        break;
    }
    case STEP_KEY: press(window, (WORD)at->a); break;
    case STEP_CHORD: {
        /* Real key events, which the system routes to the window in front. The last
         * word after a + names the key: a letter, f1, f5, f6, f12, tab, space or left. */
        const bool ctrl = strstr(at->text, "ctrl") != NULL, shift = strstr(at->text, "shift") != NULL,
                   alt = strstr(at->text, "alt") != NULL;
        const char *name = strrchr(at->text, '+');
        name = name ? name + 1 : at->text;
        const WORD letter = !strcmp(name, "f1") ? VK_F1 : !strcmp(name, "f2") ? VK_F2 : !strcmp(name, "f3") ? VK_F3
                          : !strcmp(name, "f8") ? VK_F8 : !strcmp(name, "up") ? VK_UP : !strcmp(name, "down") ? VK_DOWN
                          : !strcmp(name, "slash") ? VK_OEM_2 : !strcmp(name, "comma") ? VK_OEM_COMMA
                          : !strcmp(name, "plus") ? VK_OEM_PLUS : !strcmp(name, "minus") ? VK_OEM_MINUS : !strcmp(name, "f5") ? VK_F5 : !strcmp(name, "f6") ? VK_F6
                          : !strcmp(name, "f12") ? VK_F12 : !strcmp(name, "tab") ? VK_TAB
                          : !strcmp(name, "space") ? VK_SPACE : !strcmp(name, "left") ? VK_LEFT
                          : (WORD)toupper((unsigned char)name[0]);
        INPUT events[10] = {0};
        size_t n = 0;
        const WORD keys[4] = {ctrl ? VK_CONTROL : 0, shift ? VK_SHIFT : 0, alt ? VK_MENU : 0, letter};
        for (size_t i = 0; i < 4; ++i) {
            if (keys[i]) events[n++] = (INPUT){.type = INPUT_KEYBOARD, .ki = {.wVk = keys[i]}};
        }
        for (size_t i = 4; i-- > 0;) {
            if (keys[i]) events[n++] = (INPUT){.type = INPUT_KEYBOARD, .ki = {.wVk = keys[i], .dwFlags = KEYEVENTF_KEYUP}};
        }
        SetForegroundWindow(window);
        SendInput((UINT)n, events, sizeof(INPUT));
        break;
    }
    case STEP_SAVE_AS: {
        size_t length;
        char *text = editor_copy_text(app->tab->ed, &length);
        if (text && file_save_as(&app->tab->file, at->text, text, length) == FILE_OK) editor_mark_saved(app->tab->ed);
        free(text);
        paint(app);
        break;
    }
    case STEP_OPEN: open_path(app, at->text); break;
    case STEP_MENU: {
        const unsigned chosen = menu_find_id(at->text);
        if (chosen) SendMessageW(window, WM_COMMAND, chosen, 0);
        else fprintf(stderr, "reml-ide: no menu item %s\n", at->text);
        break;
    }
    case STEP_DRAG: {
        const int to_x = (int)(short)LOWORD(at->pick), to_y = (int)(short)HIWORD(at->pick);
        SendMessageW(window, WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(at->a, at->b));
        SendMessageW(window, WM_MOUSEMOVE, MK_LBUTTON, MAKELPARAM((at->a + to_x) / 2, (at->b + to_y) / 2));
        SendMessageW(window, WM_MOUSEMOVE, MK_LBUTTON, MAKELPARAM(to_x, to_y));
        SendMessageW(window, WM_LBUTTONUP, 0, MAKELPARAM(to_x, to_y));
        break;
    }
    case STEP_MIDDLE: {
        const int to_x = (int)(short)LOWORD(at->pick), to_y = (int)(short)HIWORD(at->pick);
        SendMessageW(window, WM_MBUTTONDOWN, MK_MBUTTON, MAKELPARAM(at->a, at->b));
        SendMessageW(window, WM_MOUSEMOVE, MK_MBUTTON, MAKELPARAM(to_x, to_y));
        SendMessageW(window, WM_MBUTTONUP, 0, MAKELPARAM(to_x, to_y));
        break;
    }
    case STEP_HOLD: /* A key held down: pressed now, released later. */
        SendMessageW(window, WM_KEYDOWN, at->a, 1);
        platform_after(at->b / 1000.0, release_held, app);
        app->held_key = at->a;
        return;
    case STEP_CONTEXT:
        app->menu_pick = at->pick;
        SendMessageW(window, WM_RBUTTONDOWN, MK_RBUTTON, MAKELPARAM(at->a, at->b));
        SendMessageW(window, WM_RBUTTONUP, 0, MAKELPARAM(at->a, at->b));
        break;
    case STEP_RUN:
    case STEP_CHECK:
        if (!editor_modified(app->tab->ed) || save(app, THEN_NOTHING)) start_job(app, at->kind == STEP_CHECK);
        break;
    case STEP_CLOSE: {
        uint64_t request;
        wh_window_request_close(app->window, &request);
        break;
    }
    case STEP_CLICK:
        SendMessageW(window, WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(at->a, at->b));
        SendMessageW(window, WM_LBUTTONUP, 0, MAKELPARAM(at->a, at->b));
        break;
    case STEP_WHEEL: {
        POINT where = {100, 100};
        ClientToScreen(window, &where);
        SendMessageW(window, WM_MOUSEWHEEL, MAKEWPARAM(0, (short)(at->a * WHEEL_DELTA)), MAKELPARAM(where.x, where.y));
        break;
    }
    }
    platform_after(0.15, run_step, app);
}

static void window_event(wh_window *window, const wh_event *event, void *context)
{
    app_state *app = context;
    if (event->kind == WH_CLOSE_REQUESTED) {
        /* The window stays until the changes are settled, which may take questions. */
        wh_window_resolve_close(window, event->state.pending_close, WH_CLOSE_CANCEL);
        platform_enqueue(ask_to_quit, app);
    } else if (event->kind == WH_CLOSED) {
        app->closing = true;
        PostQuitMessage(0);
    }
}

static bool may_quit(void *context)
{
    (void)context;
    return true;
}

/* The arguments as UTF-8. The ones main gets are in the ANSI code page. */
static char **utf8_arguments(int *count)
{
    wchar_t **wide = CommandLineToArgvW(GetCommandLineW(), count);
    if (!wide) return NULL;
    char **list = calloc((size_t)*count + 1, sizeof(*list));
    for (int i = 0; list && i < *count; ++i) {
        const int size = WideCharToMultiByte(CP_UTF8, 0, wide[i], -1, NULL, 0, NULL, NULL);
        list[i] = size ? malloc((size_t)size) : NULL;
        if (!list[i]) fail("arguments");
        WideCharToMultiByte(CP_UTF8, 0, wide[i], -1, list[i], size, NULL, NULL);
    }
    LocalFree(wide);
    return list;
}

/* Where what is kept for the next start goes: %LOCALAPPDATA%\\Reml\\IDE. */
static char *state_directory(void)
{
    const wchar_t *base = _wgetenv(L"LOCALAPPDATA");
    char *utf8 = base ? win_utf8(base) : NULL;
    if (!utf8) return NULL;
    char *path = malloc(strlen(utf8) + 16);
    if (path) sprintf(path, "%s/Reml/IDE", utf8);
    free(utf8);
    return path;
}

static tab *restored_tab(void *context)
{
    return new_tab(context);
}

int main(void)
{
    int argc;
    char **argv = utf8_arguments(&argc);
    if (!argv) fail("arguments");
    const char *path = NULL, *capture = NULL, *dump = NULL, *dump_tabs = NULL, *state = NULL, *dump_panel = NULL,
               *dump_state = NULL;
    int seconds = 3, answer = -1;
    const char *settings_domain = NULL;
    bool timed = false;
    for (int i = 1; i < argc; ++i) {
        const bool more = i + 1 < argc;
        if (!strcmp(argv[i], "--capture") && more) capture = argv[++i];
        else if (!strcmp(argv[i], "--dump") && more) dump = argv[++i];
        else if (!strcmp(argv[i], "--seconds") && more) {
            seconds = atoi(argv[++i]);
            timed = true;
        }
        else if (step_count < MAX_STEPS && !strcmp(argv[i], "--type") && more)
            steps[step_count++] = (step){STEP_TYPE, argv[++i], 0, 0};
        else if (!strcmp(argv[i], "--answer") && more) answer = atoi(argv[++i]);
        else if (step_count < MAX_STEPS && !strcmp(argv[i], "--chord") && more)
            steps[step_count++] = (step){STEP_CHORD, argv[++i], 0, 0};
        else if (step_count < MAX_STEPS && !strcmp(argv[i], "--save-as") && more)
            steps[step_count++] = (step){STEP_SAVE_AS, argv[++i], 0, 0};
        else if (!strcmp(argv[i], "--settings") && more) settings_domain = argv[++i];
        else if (step_count < MAX_STEPS && (!strcmp(argv[i], "--drag") || !strcmp(argv[i], "--middle-drag")) && more) {
            const step_kind kind = argv[i][2] == 'm' ? STEP_MIDDLE : STEP_DRAG;
            int x = 0, y = 0, to_x = 0, to_y = 0;
            if (sscanf(argv[++i], "%d,%d,%d,%d", &x, &y, &to_x, &to_y) != 4) fail("--drag X,Y,TOX,TOY");
            steps[step_count++] = (step){kind, NULL, x, y, (int)MAKELPARAM(to_x, to_y)};
        }
        else if (step_count < MAX_STEPS && !strcmp(argv[i], "--hold") && more) {
            int milliseconds = 0;
            char name[16] = "";
            if (sscanf(argv[++i], "%15[a-z],%d", name, &milliseconds) != 2) fail("--hold KEY,MS");
            int key = 0;
            for (size_t k = 0; k < sizeof(named_keys) / sizeof(named_keys[0]); ++k) {
                if (!strcmp(name, named_keys[k].name)) key = named_keys[k].key;
            }
            if (!key) fail("unknown key name");
            steps[step_count++] = (step){STEP_HOLD, NULL, key, milliseconds};
        }
        else if (step_count < MAX_STEPS && !strcmp(argv[i], "--menu") && more)
            steps[step_count++] = (step){STEP_MENU, argv[++i], 0, 0};
        else if (step_count < MAX_STEPS && !strcmp(argv[i], "--context") && more) {
            int x = 0, y = 0, pick = 99; /* 99: the menu is only listed. */
            if (sscanf(argv[++i], "%d,%d,%d", &x, &y, &pick) < 2) fail("--context X,Y[,N]");
            steps[step_count++] = (step){STEP_CONTEXT, NULL, x, y, pick};
        }
        else if (step_count < MAX_STEPS && !strcmp(argv[i], "--open") && more)
            steps[step_count++] = (step){STEP_OPEN, argv[++i], 0, 0};
        else if (!strcmp(argv[i], "--dump-tabs") && more) dump_tabs = argv[++i];
        else if (!strcmp(argv[i], "--state") && more) state = argv[++i];
        else if (!strcmp(argv[i], "--dump-panel") && more) dump_panel = argv[++i];
        else if (!strcmp(argv[i], "--dump-state") && more) dump_state = argv[++i];
        else if (step_count < MAX_STEPS && !strcmp(argv[i], "--run"))
            steps[step_count++] = (step){STEP_RUN, NULL, 0, 0};
        else if (step_count < MAX_STEPS && !strcmp(argv[i], "--check"))
            steps[step_count++] = (step){STEP_CHECK, NULL, 0, 0};
        else if (step_count < MAX_STEPS && !strcmp(argv[i], "--close"))
            steps[step_count++] = (step){STEP_CLOSE, NULL, 0, 0};
        else if (step_count < MAX_STEPS && !strcmp(argv[i], "--wheel") && more)
            steps[step_count++] = (step){STEP_WHEEL, NULL, atoi(argv[++i]), 0};
        else if (step_count < MAX_STEPS && !strcmp(argv[i], "--click") && more) {
            int x = 0, y = 0;
            if (sscanf(argv[++i], "%d,%d", &x, &y) != 2) fail("--click X,Y");
            steps[step_count++] = (step){STEP_CLICK, NULL, x, y};
        } else if (step_count < MAX_STEPS && !strcmp(argv[i], "--key") && more) {
            int key = 0;
            ++i;
            for (size_t k = 0; k < sizeof(named_keys) / sizeof(named_keys[0]); ++k) {
                if (!strcmp(argv[i], named_keys[k].name)) key = named_keys[k].key;
            }
            if (!key) fail("unknown key name");
            steps[step_count++] = (step){STEP_KEY, NULL, key, 0};
        } else if (argv[i][0] != '-') path = argv[i];
        else fail("usage: reml-ide [file] [--type t] [--key k] [--click x,y] [--wheel n] [--dump f] [--capture p --seconds n]");
    }

    static app_state app;
    app.answer = answer;
    app.menu_pick = -1;
    app.theme = theme_get(0, true);
    app.settings = settings_default();
    app.list_painter = rows_create(12);
    app.tabs = tabs_create();
    app.suggest = completion_create();
    app.files = explorer_create();
    app.watch = watcher_create();
    app.panel = editor_create("", 0);
    if (!app.panel) fail("panel");
    /* Scripted runs neither read nor keep the user's settings, unless told where. */
    const bool own = !step_count && !capture && !dump && !dump_tabs && !dump_panel && !dump_state && !timed;
    if (!settings_domain && own) {
        const char *domain = getenv("REML_IDE_SETTINGS");
        settings_domain = domain && *domain ? domain : "dev.reml.ide.native";
    }
    app.settings_domain = settings_domain;
    app.tree_wanted = settings_domain ? settings_load_length(settings_domain, "tree_width", TREE_WIDTH) : TREE_WIDTH;
    app.panel_wanted = settings_domain ? settings_load_length(settings_domain, "panel_height", PANEL_HEIGHT)
                                       : PANEL_HEIGHT;
    if (settings_domain) {
        app.settings = settings_load(settings_domain);
        apply_tools(&app);
    } else {
        app.settings.mode = MODE_DARK; /* Comparable pictures. */
    }
    if (!app.list_painter || !app.tabs || !app.suggest || !app.files || !app.watch || !new_tab(&app)) fail("tabs");
    app.tab = tabs_active(app.tabs);
    rows_set_note_color(app.list_painter, app.theme->dim);
    editor_set_read_only(app.panel, app.theme->panel);
    app.panel_top = 1e9;
    CoInitializeEx(NULL, COINIT_APARTMENTTHREADED); /* For the file dialogs. */

    /* Scripted runs leave the user's own state alone unless told where to keep theirs. */
    char *own_state = NULL;
    if (!state && !step_count && !capture && !dump && !dump_tabs && !dump_panel && !dump_state && !timed) state = own_state = state_directory();
    app.keep = state ? session_open(state) : NULL;
    free(own_state);
    char *folder = NULL;
    const size_t restored = app.keep ? session_restore(app.keep, app.tabs, restored_tab, &app, NULL, &folder) : 0;
    if (folder) tree_open_folder(&app, folder);
    free(folder);
    if (restored) {
        tab *first = tabs_at(app.tabs, 0);
        app.tab = tabs_active(app.tabs);
        if (first != app.tab && tab_blank(first)) tabs_close(app.tabs, first);
        app.tab = tabs_active(app.tabs);
    }
    if (path) open_path(&app, path);
    if (!path && !restored && !editor_load(app.tab->ed, sample, sizeof(sample) - 1)) fail("editor");

    if (!SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)) fail("DPI awareness");
    if (wh_win32_initialize() != WH_OK) fail("window system");
    wh_win32_loop *loop;
    wh_context *host;
    if (wh_win32_loop_open(&loop) != WH_OK || wh_context_create(&host) != WH_OK) fail("event loop");
    const wh_window_options options = {.title = "Reml IDE", .width = 900, .height = 600,
                                       .handler = window_event, .userdata = &app};
    if (wh_window_create(host, &options, &app.window) != WH_OK) fail("window");

    app.surface = uisurface_create();
    const uisurface_win32_options surface_options = {.background_rgb = 0x1e1e1e, .redraw = redraw, .context = &app};
    if (!app.surface || uisurface_win32_attach(app.surface, wh_win32_window(app.window), &surface_options) != UISURFACE_OK)
        fail("surface");
    static const wh_input_callbacks callbacks = {on_key, on_command, on_pointer, on_scroll, on_focus};
    if (wh_input_create(app.window, &callbacks, &app, &app.input) != WH_OK) fail("input");
    wh_input_set_key_priority(app.input, true); /* Ctrl+Tab goes to the tabs, not to the editor. */

    /* The input method sees the window's messages before the input does. */
    const ime_config config = {sizeof(config), IME_BACKEND_WIN32_IMM32};
    ime_client client = forwarding_client(&app);
    if (ime_runtime_create(&config, &app.runtime) != IME_OK ||
        ime_win32_attach(app.runtime, wh_win32_window(app.window), &app.ime_surface) != IME_OK ||
        !SetWindowSubclass(wh_win32_window(app.window), ime_filter, 1, (DWORD_PTR)&app) ||
        ime_context_create(app.ime_surface, &client, &app.ime) != IME_OK) fail("input method");

    platform_set_quit_handler(may_quit, &app);
    menus_install(&app);
    platform_observe_appearance(appearance_changed, &app);
    apply_appearance(&app);
    keys_settings_changed(&app);
    apply_key_repeat(&app);
    restore_window(&app);
    access_start(&app); /* Before the window shows, as UI Automation asks then. */
    wh_window_set_shown(app.window, true);
    wh_window_request_focus(app.window);
    wh_input_take_focus(app.input);

    /* The tab shown from the start, which may have been restored: its watch, its place
     * in the list, the language server and what happened to its file meanwhile. */
    show_document(&app);
    sync_disk(&app);
    watch_due(&app);
    if (step_count) platform_after(0.5, run_step, &app);
    const ULONGLONG end = GetTickCount64() + (ULONGLONG)seconds * 1000;
    bool captured = false;
    for (;;) {
        platform_run_due();
        int wait = platform_wait_ms();
        if (wait < 0 || wait > 100) wait = capture || timed ? 100 : wait;
        if (wh_win32_loop_dispatch(loop, wait) != WH_OK) break; /* WM_QUIT */
        if ((capture || timed) && !captured && GetTickCount64() >= end) {
            uisurface_image image;
            const uisurface_metrics metrics = uisurface_get_metrics(app.surface);
            if (capture && (!uisurface_get_image(app.surface, &image) ||
                !platform_write_png(image.rgba, (int)metrics.pixel_width, (int)metrics.pixel_height, image.stride, capture)))
                fail("cannot write the picture");
            captured = true;
            keep_window(&app);
            access_stop(&app);
            wh_window_destroy(app.window); /* Closes it, which ends the loop. */
            app.window = NULL;
        }
    }

    platform_cancel(app.blink);
    platform_cancel(app.watch_timer);
    if (dump_panel) {
        size_t size;
        char *all = editor_copy_text(app.panel, &size);
        FILE *out = all ? fopen(dump_panel, "wb") : NULL;
        if (out) {
            fwrite(all, 1, size, out);
            fclose(out);
        }
        free(all);
    }
    if (dump_state) {
        FILE *out = fopen(dump_state, "wb");
        if (out) {
            const document *doc = editor_document(app.tab->ed);
            const size_t caret = (size_t)doc->selection.cursor, line = doc_line_of(doc, caret);
            char *chosen = editor_copy_selection(app.tab->ed);
            fprintf(out, "note: %s\ncaret: %zu:%zu\nselected: %s\nserver: %s\ncompletion: %zu\n", app.note, line + 1,
                    caret - doc_line_start(doc, line) + 1, chosen ? chosen : "", app.server ? "on" : "off",
                    completion_count(app.suggest));
            fprintf(out, "focus: %s\nbox: %d %zu/%zu %s\n",
                    app.box.mode ? "box" : app.tree_focus ? "tree" : "editor", app.box.mode, app.box.selected,
                    app.box.count, app.box.mode ? app.box.status : "");
            for (size_t i = 0; i < app.box.count && i < 8; ++i) fprintf(out, "  row %s\n", app.box.rows[i]);
            for (size_t r = 0; explorer_root(app.files) && r < uic_tree_row_count(explorer_tree(app.files)) && r < 40; ++r) {
                char *one = explorer_path(app.files, uic_tree_row(explorer_tree(app.files), r, NULL));
                const bool chosen = one && pathset_contains(&app.tree_set, one);
                fprintf(out, "  tree %s%s\n", chosen ? "*" : " ", one ? one + strlen(explorer_root(app.files)) : "");
                free(one);
            }
            for (size_t i = 0; i < completion_count(app.suggest); ++i)
                fprintf(out, "  %s\t%s\n", completion_label(app.suggest, i), completion_source(app.suggest, i));
            char shown[600];
            status_text(&app, shown, sizeof(shown));
            fprintf(out, "widths: %.0f %.0f scroll: %.0f %.0f\n", app.tree_wanted, app.panel_wanted,
                    app.tree_scroll, app.tree_scroll_x);

            fprintf(out, "status: %s\nfind: %d focus %d %s\nmenu: %s\nfont: %d numbers: %d dark: %d keymap: %d\n",
                    shown, app.find_shown, app.find_focus, app.find_message, app.menu_shown, app.settings.font_size,
                    app.settings.line_numbers, platform_is_dark(), app.settings.keymap);
            size_t marked;
            problems_marks(app.tab->found, &marked);
            fprintf(out, "marks: %zu\n", marked);
            free(chosen);
            fclose(out);
        }
    }
    if (dump_tabs) {
        FILE *out = fopen(dump_tabs, "wb");
        for (size_t i = 0; out && i < tabs_count(app.tabs); ++i) {
            const tab *one = tabs_at(app.tabs, i);
            char label[512];
            tabs_label(app.tabs, one, label, sizeof(label));
            fprintf(out, "%s%s%s\n", one == app.tab ? ">" : " ", editor_modified(one->ed) ? "*" : " ", label);
        }
        if (out) fclose(out);
    }
    if (dump) {
        size_t size;
        char *all = editor_copy_text(app.tab->ed, &size);
        FILE *out = all ? fopen(dump, "wb") : NULL;
        if (out) {
            fwrite(all, 1, size, out);
            fclose(out);
        }
        free(all);
    }
    access_stop(&app);
    platform_observe_appearance(NULL, NULL);
    if (app.preferences) DestroyWindow(app.preferences);
    keys_destroy(&app);
    if (app.ime) ime_context_destroy(app.ime);
    if (app.ime_surface) {
        if (app.window) RemoveWindowSubclass(wh_win32_window(app.window), ime_filter, 1);
        ime_surface_destroy(app.ime_surface);
    }
    if (app.runtime) ime_runtime_destroy(app.runtime);
    if (app.input) wh_input_destroy(app.input);
    uisurface_destroy(app.surface);
    if (app.window) wh_window_destroy(app.window);
    wh_context_destroy(host);
    wh_win32_loop_close(loop);
    platform_cancel(app.keep_timer);
    platform_cancel(app.change_timer);
    task_destroy(app.job);
    task_destroy(app.checker);
    free(app.checker_output);
    completion_destroy(app.suggest);
    lsp_destroy(app.server);
    editor_destroy(app.panel);
    tabs_destroy(app.tabs);
    session_close(app.keep);
    box_destroy(&app);
    find_destroy(&app);
    free(app.menu_path);
    tree_drag_end(&app);
    explorer_destroy(app.files);
    watcher_destroy(app.watch);
    free(app.tree_sel);
    free(app.tree_anchor);
    pathset_clear(&app.tree_set);
    pathset_clear(&app.clip);
    rows_destroy(app.list_painter);
    return 0;
}
