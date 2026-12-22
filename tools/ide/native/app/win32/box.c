/* The input box over the editor: the name of a new or renamed file, a file to
 * open by name, and a search of the folder's text. The field is an editor, so
 * that the IME, the clipboard and undo work in it as in the document. */
#include "app.h"

#include "platform.h"
#include "platform_win32.h"
#include "tree_model.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum { BOX_FILE_LIMIT = 50000, BOX_TEXT_LIMIT = 1024 * 1024, BOX_SLICE_MS = 20, BOX_ROW_BYTES = 240 };

static void forget_rows(input_box *box)
{
    for (size_t i = 0; i < box->count; ++i) {
        free(box->rows[i]);
        if (box->paths) free(box->paths[i]);
    }
    box->count = box->selected = box->first = 0;
}

static void stop_search(input_box *box)
{
    platform_cancel(box->search);
    box->search = NULL;
}

static bool add_row(input_box *box, const char *text, const char *path, size_t line)
{
    if (box->count == box->capacity) {
        const size_t capacity = box->capacity ? box->capacity * 2 : 64;
        char **rows = realloc(box->rows, capacity * sizeof(*rows));
        if (!rows) return false;
        box->rows = rows;
        char **paths = realloc(box->paths, capacity * sizeof(*paths));
        if (!paths) return false;
        box->paths = paths;
        size_t *lines = realloc(box->lines, capacity * sizeof(*lines));
        if (!lines) return false;
        box->lines = lines;
        box->capacity = capacity;
    }
    box->rows[box->count] = _strdup(text);
    box->paths[box->count] = _strdup(path);
    box->lines[box->count] = line;
    if (!box->rows[box->count] || !box->paths[box->count]) return false;
    ++box->count;
    return true;
}

static char *field_text(const input_box *box)
{
    size_t length;
    char *text = editor_copy_text(box->field, &length);
    if (text) text[strcspn(text, "\r\n")] = '\0';
    return text;
}

static void list_files(app_state *app, const char *query)
{
    input_box *box = &app->box;
    size_t found[200];
    const size_t total = finder_rank(box->files, query, found, 200);
    forget_rows(box);
    for (size_t i = 0; i < total && i < 200; ++i)
        add_row(box, finder_path(box->files, found[i]), finder_path(box->files, found[i]), 0);
    snprintf(box->status, sizeof(box->status), "%zu 件%s%s", total, total > 200 ? "（先頭の 200 件を表示）" : "",
             box->truncated ? "（ファイルが多いため一部だけ列挙）" : "");
}

/* Adds the lines of one file that hold the phrase. */
static void search_file(input_box *box, const char *name)
{
    char *path = join_path(box->root, name);
    wchar_t *wide = path ? win_wide(path) : NULL;
    FILE *file = wide ? _wfopen(wide, L"rb") : NULL;
    free(wide);
    free(path);
    if (!file) return;
    char *text = malloc(BOX_TEXT_LIMIT + 1);
    const size_t size = text ? fread(text, 1, BOX_TEXT_LIMIT + 1, file) : 0;
    fclose(file);
    /* Large files and binary ones are passed over. */
    if (!text || size > BOX_TEXT_LIMIT || memchr(text, '\0', size)) {
        free(text);
        return;
    }
    text[size] = '\0';
    size_t line = 1;
    for (char *at = text; at < text + size && box->count < BOX_HIT_LIMIT; ++line) {
        char *end = strchr(at, '\n');
        if (end) *end = '\0';
        if (strstr(at, box->phrase)) {
            const char *rest = at;
            while (*rest == ' ' || *rest == '\t') ++rest;
            size_t length = strcspn(rest, "\r");
            if (length > BOX_ROW_BYTES) {
                length = BOX_ROW_BYTES;
                while (length && ((unsigned char)rest[length] & 0xc0) == 0x80) --length;
            }
            char row[BOX_ROW_BYTES + PATH_MAX + 32];
            snprintf(row, sizeof(row), "%s:%zu  %.*s", name, line, (int)length, rest);
            if (!add_row(box, row, name, line)) break;
        }
        if (!end) break;
        at = end + 1;
    }
    free(text);
}

/* A part of the search, so that the window keeps answering. */
static void search_slice(void *context)
{
    app_state *app = context;
    input_box *box = &app->box;
    platform_cancel(box->search);
    box->search = NULL;
    const ULONGLONG started = GetTickCount64();
    const size_t files = finder_count(box->files);
    while (box->next_file < files && box->count < BOX_HIT_LIMIT && GetTickCount64() - started < BOX_SLICE_MS)
        search_file(box, finder_path(box->files, box->next_file++));
    const bool done = box->next_file >= files || box->count >= BOX_HIT_LIMIT;
    snprintf(box->status, sizeof(box->status), "%zu 件%s", box->count,
             !done ? "（検索中…）" : box->count >= BOX_HIT_LIMIT ? "（上限に達したため打ち切り）" : "");
    if (!done) box->search = platform_after(0.001, search_slice, app);
    paint(app);
}

static void start_search(app_state *app, const char *phrase)
{
    input_box *box = &app->box;
    stop_search(box);
    forget_rows(box);
    free(box->phrase);
    box->phrase = _strdup(phrase);
    box->next_file = 0;
    if (!box->phrase || !*box->phrase) return;
    search_slice(app);
}

void box_changed(app_state *app)
{
    input_box *box = &app->box;
    if (box->mode == BOX_NONE || editor_document(box->field)->composing) return;
    const uint64_t version = editor_document(box->field)->text_version;
    if (version == box->seen_version) return;
    box->seen_version = version;
    char *text = field_text(box);
    if (!text) return;
    if (box->mode == BOX_NAME) {
        const char *problem = tree_name_problem(app, text);
        const char *doing = box->name_op == NAME_RENAME ? "Enter で名前を変えます"
                          : box->name_op == NAME_NEW_FILE ? "Enter でファイルを作ります" : "Enter でフォルダを作ります";
        snprintf(box->status, sizeof(box->status), "%s", problem ? problem : doing);
    } else if (box->mode == BOX_LINE) {
        snprintf(box->status, sizeof(box->status), "行番号（120 または 120:5）を入れて Enter");
    } else if (box->mode == BOX_FILE) {
        list_files(app, text);
    } else if (!box->phrase || strcmp(text, box->phrase)) {
        stop_search(box);
        snprintf(box->status, sizeof(box->status), "%s",
                 box->phrase ? "Enter で検索し直します" : "Enter で検索します（. で始まるフォルダは除く）");
    }
    free(text);
}

/* Lets go of what one showing of the box holds. */
static void release(input_box *box)
{
    stop_search(box);
    forget_rows(box);
    finder_free(box->files);
    box->files = NULL;
    free(box->root);
    free(box->folder);
    free(box->from);
    free(box->phrase);
    box->root = box->folder = box->from = box->phrase = NULL;
    box->mode = BOX_NONE;
    box->area = box->list = (uisurface_rect){0};
}

void box_close(app_state *app)
{
    if (app->box.mode == BOX_NONE) return;
    end_composition(app);
    release(&app->box);
    focus_changed(app);
}

static void field_edited(void *context) { edited(context); }

/* Shows the empty box, or one with a text to change. */
static bool show(app_state *app, int mode, const char *initial)
{
    input_box *box = &app->box;
    end_composition(app);
    dismiss(app);
    box_close(app);
    if (!box->field) {
        box->field = editor_create("", 0);
        if (!box->field) return false;
    }
    if (!editor_load(box->field, initial, strlen(initial))) return false;
    editor_on_ime_edit(box->field, field_edited, app);
    editor_go_to(box->field, 1, strlen(initial) + 1);
    box->mode = mode;
    box->status[0] = '\0';
    box->seen_version = UINT64_MAX;
    return true; /* The caller gives it the keys once it has what it lists. */
}

void box_open_name(app_state *app, int op, const char *folder, const char *from, const char *initial)
{
    char *in = _strdup(folder), *old = from ? _strdup(from) : NULL, *name = _strdup(initial);
    if (in && name && show(app, BOX_NAME, name)) {
        app->box.name_op = op;
        app->box.folder = in;
        app->box.from = old;
        in = old = NULL;
        focus_changed(app);
    }
    free(in);
    free(old);
    free(name);
}

/* The folder to look in: the open one, or the one holding this file. */
static char *search_root(app_state *app)
{
    const char *root = explorer_root(app->files);
    if (root) return _strdup(root);
    if (!app->tab->file.path) return NULL;
    char *copy = _strdup(app->tab->file.path);
    char *slash = copy ? strrchr(copy, '/') : NULL;
    if (!slash) {
        free(copy);
        return NULL;
    }
    *slash = '\0';
    return copy;
}

static void open_search(app_state *app, int mode)
{
    if (busy(app)) return;
    tree_focus_set(app, false);
    char *root = search_root(app);
    if (!root) {
        say(app, "フォルダを開くか、保存したファイルを開いてから使います");
        paint(app);
        return;
    }
    bool truncated = false;
    finder_files *files = finder_scan(root, BOX_FILE_LIMIT, &truncated);
    if (!files || !show(app, mode, "")) {
        say(app, "フォルダを読めません");
        finder_free(files);
        free(root);
        paint(app);
        return;
    }
    app->box.root = root;
    app->box.files = files;
    app->box.truncated = truncated;
    focus_changed(app);
}

void box_open_line(app_state *app)
{
    if (busy(app)) return;
    tree_focus_set(app, false);
    if (show(app, BOX_LINE, "")) focus_changed(app);
}

void box_open_files(app_state *app) { open_search(app, BOX_FILE); }
void box_open_text(app_state *app) { open_search(app, BOX_TEXT); }

static void accept(app_state *app)
{
    input_box *box = &app->box;
    end_composition(app);
    box_changed(app);
    char *text = field_text(box);
    if (!text) return;
    if (box->mode == BOX_NAME) {
        if (!tree_name_problem(app, text)) {
            const int op = box->name_op;
            char *folder = _strdup(box->folder), *from = box->from ? _strdup(box->from) : NULL;
            box_close(app);
            if (folder) tree_name_commit(app, op, folder, from, text);
            free(folder);
            free(from);
        }
    } else if (box->mode == BOX_LINE) {
        unsigned long line = 0, column = 1;
        if (sscanf(text, "%lu:%lu", &line, &column) >= 1 && line) {
            box_close(app);
            editor_go_to(app->tab->ed, line, column ? column : 1);
            edited(app);
        }
    } else if (box->mode == BOX_TEXT && (!box->phrase || strcmp(text, box->phrase))) {
        start_search(app, text);
    } else if (box->selected < box->count) {
        char *path = join_path(box->root, box->paths[box->selected]);
        const size_t line = box->mode == BOX_TEXT ? box->lines[box->selected] : 0;
        box_close(app);
        if (path) open_path(app, path);
        if (path && line) {
            editor_go_to(app->tab->ed, line, 1);
            edited(app);
        }
        free(path);
    }
    free(text);
    paint(app);
}

static void move(input_box *box, int step)
{
    if (!box->count) return;
    if (step < 0) box->selected = box->selected ? box->selected - 1 : box->count - 1;
    else box->selected = box->selected + 1 < box->count ? box->selected + 1 : 0;
}

bool box_command(app_state *app, wh_command command, bool extend)
{
    input_box *box = &app->box;
    if (command == WH_COMMAND_CANCEL) {
        if (editor_document(box->field)->composing) ime_context_reset(app->ime);
        else box_close(app);
        paint(app);
        return true;
    }
    end_composition(app);
    switch (command) {
    case WH_COMMAND_NEWLINE: accept(app); return true;
    case WH_COMMAND_TAB: return true;
    case WH_COMMAND_MOVE_UP:
    case WH_COMMAND_MOVE_DOWN:
        move(box, command == WH_COMMAND_MOVE_UP ? -1 : 1);
        paint(app);
        return true;
    case WH_COMMAND_COPY:
    case WH_COMMAND_CUT: {
        char *text = editor_copy_selection(box->field);
        if (text) platform_clipboard_write(text);
        free(text);
        if (command == WH_COMMAND_CUT) editor_delete_selection(box->field);
        break;
    }
    case WH_COMMAND_PASTE: {
        char *text = platform_clipboard_read();
        if (text) {
            text[strcspn(text, "\r\n")] = '\0'; /* The field is one line. */
            editor_paste(box->field, text);
        }
        free(text);
        break;
    }
    case WH_COMMAND_UNDO: editor_undo(box->field); break;
    case WH_COMMAND_REDO: editor_redo(box->field); break;
    default:
        if (!editor_command(box->field, command, extend)) return false;
    }
    edited(app);
    return true;
}

static bool within(uisurface_rect area, double x, double y)
{
    return x >= area.x && x < area.x + area.width && y >= area.y && y < area.y + area.height;
}

void box_pointer(app_state *app, const wh_pointer *pointer)
{
    input_box *box = &app->box;
    if (pointer->kind == WH_POINTER_DOWN && within(box->list, pointer->x, pointer->y)) {
        const size_t row = box->first + (size_t)((pointer->y - box->list.y) / rows_height(app->list_painter));
        if (row < box->count) {
            box->selected = row;
            accept(app);
        }
        return;
    }
    if (pointer->kind == WH_POINTER_DOWN && !within(box->area, pointer->x, pointer->y)) {
        box_close(app);
        paint(app);
        return;
    }
    end_composition(app);
    editor_pointer(box->field, pointer);
    paint(app);
}

void box_wheel(app_state *app, const wh_scroll *scroll)
{
    if (scroll->delta_y) move(&app->box, scroll->delta_y > 0 ? -1 : 1);
    paint(app);
}

void box_paint(app_state *app, uisurface_rect space)
{
    input_box *box = &app->box;
    if (box->mode == BOX_NONE) return;
    const double row = rows_height(app->list_painter);
    const double width = space.width - 40 < 620 ? space.width - 40 : 620;
    if (width < 80) return;
    const double x = (double)(long)(space.x + (space.width - width) / 2), y = space.y + 8;
    const double field = row + 16;
    size_t shown = box->count < BOX_ROWS ? box->count : BOX_ROWS;
    const double room = (space.height - 16 - field - row) / row;
    if ((double)shown > room) shown = room > 0 ? (size_t)room : 0;
    if (box->selected < box->first) box->first = box->selected;
    if (shown && box->selected >= box->first + shown) box->first = box->selected + 1 - shown;
    if (box->first + shown > box->count) box->first = box->count - shown;

    const double height = field + (double)shown * row + row;
    box->area = (uisurface_rect){x, y, width, height};
    box->list = (uisurface_rect){x, y + field, width, (double)shown * row};
    /* The frame, then the field inside it. */
    rows_paint(app->list_painter, app->surface, (uisurface_rect){x - 1, y - 1, width + 2, height + 2}, 0, NULL, 0,
               app->theme->separator);
    rows_paint(app->list_painter, app->surface, (uisurface_rect){x, y, width, field}, 0, NULL, 0, app->theme->popup);
    editor_set_frame(box->field, x + 4, y + 4, width - 8, field - 8);
    editor_invalidate(box->field);
    editor_render(box->field, app->surface);
    row_item items[BOX_ROWS];
    for (size_t i = 0; i < shown; ++i) {
        const size_t index = box->first + i;
        items[i] = (row_item){.text = box->rows[index], .indent = 8, .color = app->theme->foreground,
                              .background = index == box->selected ? app->theme->popup_selected : 0};
    }
    if (shown) rows_paint(app->list_painter, app->surface, box->list, 0, items, shown, app->theme->popup);
    const row_item status = {.text = box->status, .indent = 8, .color = app->theme->dim};
    rows_paint(app->list_painter, app->surface, (uisurface_rect){x, y + field + (double)shown * row, width, row}, 0,
               &status, 1, app->theme->popup);
}

void box_destroy(app_state *app)
{
    release(&app->box); /* The window is gone: nothing is repainted. */
    editor_destroy(app->box.field);
    app->box.field = NULL;
    free(app->box.rows);
    free(app->box.paths);
    free(app->box.lines);
}
