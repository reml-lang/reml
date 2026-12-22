/* The search and replace bar over the document. Its two fields are editors, so
 * that the IME, the clipboard and undo work in them as in the text. */
#include "app.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum { PAD = 8, LABEL = 56, BUTTONS = 7 };
enum { B_NEXT, B_PREVIOUS, B_CASE, B_CLOSE, B_REPLACE, B_ALL, B_COUNT };

static const struct { const char *label; double width; int row; } buttons[B_COUNT] = {
    {"次へ", 52, 0}, {"前へ", 52, 0}, {"Aa", 36, 0}, {"×", 28, 0}, {"置換", 52, 1}, {"すべて置換", 96, 1}};

static uisurface_rect placed[B_COUNT], fields[2];

double find_height(const app_state *app)
{
    if (!app->find_shown) return 0;
    const double row = rows_height(app->list_painter) + PAD;
    return (app->find_replacing ? 2 : 1) * row + PAD;
}

static char *field_text(const app_state *app, int which)
{
    size_t length;
    char *text = app->find_field[which] ? editor_copy_text(app->find_field[which], &length) : NULL;
    if (text) text[strcspn(text, "\r\n")] = '\0';
    return text;
}

/* The query as typed becomes the one searched for. */
static void take_query(app_state *app)
{
    char *query = field_text(app, 0);
    if (!query) return;
    search_set(app->find, query, app->find_match_case);
    free(query);
    app->find_message[0] = '\0';
    if (app->find_shown) {
        size_t length;
        unsigned flags;
        const char *needle = search_query(app->find, &length, &flags);
        editor_set_search(app->tab->ed, needle, length, flags);
    }
}

static void found(app_state *app)
{
    hold_caret(app);
    paint(app);
}

/* Searching goes on from the selection as the query is typed. */
void find_changed(app_state *app)
{
    if (!app->find_shown || !app->find_field[0] || editor_document(app->find_field[0])->composing) return;
    const uint64_t version = editor_document(app->find_field[0])->text_version;
    if (version == app->find_seen) return;
    app->find_seen = version;
    take_query(app);
    const document *doc = editor_document(app->tab->ed);
    const uint64_t anchor = doc->selection.anchor, cursor = doc->selection.cursor;
    search_from(app->find, app->tab->ed, (size_t)(anchor < cursor ? anchor : cursor));
}

static void field_edited(void *context) { edited(context); }

static bool prepare(app_state *app)
{
    if (!app->find) app->find = search_create();
    for (int i = 0; i < 2; ++i) {
        if (app->find_field[i]) continue;
        app->find_field[i] = editor_create("", 0);
        if (!app->find_field[i]) return false;
        editor_on_ime_edit(app->find_field[i], field_edited, app);
        editor_set_line_numbers(app->find_field[i], false);
    }
    restyle(app);
    return app->find != NULL;
}

static void fill(editor *field, const char *text)
{
    if (!editor_load(field, text, strlen(text))) return;
    editor_select(field, 0, strlen(text));
}

/* The selected part of one line, which the caller frees, or NULL. */
static char *selected_phrase(app_state *app)
{
    char *text = editor_copy_selection(app->tab->ed);
    if (text && !strchr(text, '\n')) return text;
    free(text);
    return NULL;
}

void find_open(app_state *app, bool replacing)
{
    end_composition(app);
    box_close(app);
    dismiss(app);
    if (app->tree_focus) tree_focus_set(app, false);
    char *selected = selected_phrase(app);
    if (!prepare(app)) {
        free(selected);
        return;
    }
    if (selected) fill(app->find_field[0], selected);
    free(selected);
    app->find_shown = true;
    app->find_replacing = replacing || app->find_replacing;
    app->find_focus = 1;
    app->find_seen = editor_document(app->find_field[0])->text_version;
    take_query(app);
    focus_changed(app);
}

void find_close(app_state *app)
{
    if (!app->find_shown) return;
    end_composition(app);
    app->find_shown = app->find_replacing = false;
    app->find_focus = 0;
    app->find_area = (uisurface_rect){0};
    editor_set_search(app->tab->ed, NULL, 0, 0);
    focus_changed(app);
}

void find_step(app_state *app, bool backward)
{
    end_composition(app);
    size_t length = 0;
    unsigned flags;
    if (app->find) search_query(app->find, &length, &flags);
    if (!length) {
        find_open(app, false);
        return;
    }
    dismiss(app);
    app->find_message[0] = '\0';
    search_step(app->find, app->tab->ed, backward);
    found(app);
}

void find_use_selection(app_state *app)
{
    end_composition(app);
    char *selected = selected_phrase(app);
    if (!selected) return;
    if (prepare(app)) {
        fill(app->find_field[0], selected);
        app->find_seen = editor_document(app->find_field[0])->text_version;
        take_query(app);
        paint(app);
    }
    free(selected);
}

static void replace(app_state *app, bool all)
{
    end_composition(app);
    take_query(app);
    char *with = field_text(app, 1);
    if (!with) return;
    if (all) {
        const size_t count = search_replace_all(app->find, app->tab->ed, with);
        snprintf(app->find_message, sizeof(app->find_message), "%zu 件置換", count);
        app->find_message_revision = editor_document(app->tab->ed)->revision;
        /* Back to the text, where undo takes the whole replacement back. */
        if (count) {
            app->find_focus = 0;
            focus_changed(app);
        }
    } else {
        search_replace(app->find, app->tab->ed, with);
    }
    free(with);
    found(app);
}

bool find_command(app_state *app, wh_command command, bool extend)
{
    editor *field = app->find_field[app->find_focus - 1];
    if (command == WH_COMMAND_CANCEL) {
        if (editor_document(field)->composing) ime_context_reset(app->ime);
        else find_close(app);
        paint(app);
        return true;
    }
    end_composition(app);
    switch (command) {
    case WH_COMMAND_NEWLINE:
        if (app->find_focus == 2) replace(app, false);
        else find_step(app, extend);
        return true;
    case WH_COMMAND_TAB:
    case WH_COMMAND_BACKTAB:
        if (app->find_replacing) {
            app->find_focus = 3 - app->find_focus;
            focus_changed(app);
        }
        return true;
    case WH_COMMAND_COPY:
    case WH_COMMAND_CUT: {
        char *text = editor_copy_selection(field);
        if (text) platform_clipboard_write(text);
        free(text);
        if (command == WH_COMMAND_CUT) editor_delete_selection(field);
        break;
    }
    case WH_COMMAND_PASTE: {
        char *text = platform_clipboard_read();
        if (text) {
            text[strcspn(text, "\r\n")] = '\0';
            editor_paste(field, text);
        }
        free(text);
        break;
    }
    case WH_COMMAND_UNDO: editor_undo(field); break;
    case WH_COMMAND_REDO: editor_redo(field); break;
    default:
        if (!editor_command(field, command, extend)) return false;
    }
    edited(app);
    return true;
}

static bool within(uisurface_rect area, double x, double y)
{
    return x >= area.x && x < area.x + area.width && y >= area.y && y < area.y + area.height;
}

void find_press_button(app_state *app, int i)
{
    if (!app->find_shown || i < 0 || i >= B_COUNT || placed[i].width <= 0) return;
    if (i == B_NEXT) find_step(app, false);
    else if (i == B_PREVIOUS) find_step(app, true);
    else if (i == B_CASE) {
        app->find_match_case = !app->find_match_case;
        take_query(app);
        paint(app);
    } else if (i == B_CLOSE) {
        find_close(app);
        paint(app);
    } else {
        replace(app, i == B_ALL);
    }
}

bool find_button(int index, uisurface_rect *area, const char **name)
{
    static const char *const names[B_COUNT] = {"次を検索", "前を検索", "大文字と小文字を区別", "検索を閉じる",
                                               "置換", "すべて置換"};
    if (index < 0 || index >= B_COUNT) return false;
    *area = placed[index];
    *name = names[index];
    return true;
}

bool find_field_area(const app_state *app, int which, uisurface_rect *area)
{
    if (!app->find_shown || !app->find_field[which] || fields[which].width <= 0) return false;
    *area = fields[which];
    return true;
}

void find_pointer(app_state *app, const wh_pointer *pointer)
{
    if (pointer->kind == WH_POINTER_DOWN) {
        for (int i = 0; i < B_COUNT; ++i) {
            if (!within(placed[i], pointer->x, pointer->y)) continue;
            find_press_button(app, i);
            return;
        }
        for (int i = 0; i < 2; ++i) {
            if (!within(fields[i], pointer->x, pointer->y)) continue;
            end_composition(app);
            if (app->find_focus != i + 1) {
                app->find_focus = i + 1;
                focus_changed(app);
            }
        }
    }
    if (!app->find_focus) return;
    editor_pointer(app->find_field[app->find_focus - 1], pointer);
    paint(app);
}

static void label(app_state *app, uisurface_rect area, const char *text, uint32_t color, uint32_t background)
{
    const row_item item = {.text = text, .indent = 4, .color = color};
    rows_paint(app->list_painter, app->surface, area, 0, &item, 1, background);
}

void find_paint(app_state *app, uisurface_rect area)
{
    memset(placed, 0, sizeof(placed));
    memset(fields, 0, sizeof(fields));
    app->find_area = area;
    if (!app->find_shown || area.height <= 0) return;
    const double row = rows_height(app->list_painter);
    rows_paint(app->list_painter, app->surface, area, 0, NULL, 0, app->theme->status);
    const uisurface_rect bottom = {area.x, area.y + area.height - 1, area.width, 1};
    rows_paint(app->list_painter, app->surface, bottom, 0, NULL, 0, app->theme->separator);

    const double status = 120, used = 52 + 52 + 36 + 28 + status + LABEL + 4 * 4;
    double width = area.width - used - 2 * PAD;
    if (width > 360) width = 360;
    if (width < 80) width = 80;
    for (int r = 0; r < (app->find_replacing ? 2 : 1); ++r) {
        const double y = area.y + PAD / 2 + r * (row + PAD);
        label(app, (uisurface_rect){area.x + PAD, y, LABEL, row}, r ? "置換後" : "検索", app->theme->dim,
              app->theme->status);
        fields[r] = (uisurface_rect){area.x + PAD + LABEL, y, width, row + 4};
        editor_set_frame(app->find_field[r], fields[r].x, fields[r].y, fields[r].width, fields[r].height);
        editor_invalidate(app->find_field[r]);
        editor_render(app->find_field[r], app->surface);
        double x = fields[r].x + width + PAD;
        for (int i = 0; i < B_COUNT; ++i) {
            if (buttons[i].row != r) continue;
            placed[i] = (uisurface_rect){x, y, buttons[i].width, row};
            const bool on = i == B_CASE && app->find_match_case;
            label(app, placed[i], buttons[i].label, app->theme->foreground,
                  on ? app->theme->popup_selected : app->theme->popup);
            x += buttons[i].width + 4;
        }
        if (r) continue;
        const document *doc = editor_document(app->tab->ed);
        size_t length = 0;
        unsigned flags;
        search_query(app->find, &length, &flags);
        char text[64] = "";
        if (app->find_message[0] && app->find_message_revision == doc->revision) {
            snprintf(text, sizeof(text), "%s", app->find_message);
        } else if (length && !doc->composing) {
            const search_status found_now = search_count(app->find, doc);
            if (!found_now.counted) text[0] = '\0';
            else if (!found_now.count) snprintf(text, sizeof(text), "なし");
            else if (found_now.current)
                snprintf(text, sizeof(text), "%zu / %zu%s", found_now.current, found_now.count,
                         found_now.capped ? "+" : "");
            else snprintf(text, sizeof(text), "%zu%s 件", found_now.count, found_now.capped ? "+" : "");
        }
        if (text[0]) label(app, (uisurface_rect){x, y, status, row}, text, app->theme->dim, app->theme->status);
    }
}

void find_destroy(app_state *app)
{
    editor_destroy(app->find_field[0]);
    editor_destroy(app->find_field[1]);
    app->find_field[0] = app->find_field[1] = NULL;
    search_destroy(app->find);
    app->find = NULL;
}
