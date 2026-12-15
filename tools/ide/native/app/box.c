#include "app_state.h"
#include "app_services.h"

/* The input box. It floats over the editor and takes nothing from the layout. */
enum { BOX_FILE_LIMIT = 50000, BOX_HIT_LIMIT = 500, BOX_ROW_BYTES = 240 };

void open_path(app_state *app, const char *path);
bool tabs_busy(const app_state *app);

const char *name_problem(const app_state *app, const char *name);
void name_commit(app_state *app, int op, const char *folder, const char *from, const char *name);

static void box_forget_hits(app_state *app)
{
    for (size_t i = 0; i < app->box_count; ++i) {
        free(app->box_rows[i]);
        free(app->box_paths[i]);
    }
    free(app->box_rows);
    free(app->box_paths);
    free(app->box_lines);
    app->box_rows = app->box_paths = NULL;
    app->box_lines = NULL;
    app->box_count = app->box_capacity = 0;
    free(app->box_searched);
    app->box_searched = NULL;
}

void box_moved(void *context) { frame(context); }

void box_close(void *context)
{
    app_state *app = context;
    if (!palette_shown(app->box)) return;
    palette_hide(app->box);
    task_destroy(app->box_job);
    app->box_job = NULL;
    box_forget_hits(app);
    finder_free(app->box_files);
    app->box_files = NULL;
    free(app->box_root);
    app->box_root = NULL;
    free(app->name_folder);
    free(app->name_from);
    app->name_folder = app->name_from = NULL;
    wh_input_take_focus(app->input);
    frame(app);
}

/* Reads "12" or "12:5" as a line and a column, from one. */
static bool box_parse_line(const char *text, size_t *line, size_t *column)
{
    char *end;
    while (*text == ' ') ++text;
    if (*text < '0' || *text > '9') return false;
    const unsigned long first = strtoul(text, &end, 10);
    *line = first ? first : 1;
    *column = 1;
    if (*end == ':' || *end == ',') {
        const char *rest = end + 1;
        if (*rest >= '0' && *rest <= '9') {
            const unsigned long second = strtoul(rest, &end, 10);
            *column = second ? second : 1;
        }
    }
    while (*end == ' ') ++end;
    return !*end;
}

void box_changed(void *context)
{
    app_state *app = context;
    char *text = palette_copy_text(app->box);
    if (!text) return;
    char status[160];
    if (app->box_mode == BOX_NAME) {
        const char *problem = name_problem(app, text);
        const char *doing = app->name_op == NAME_RENAME ? "Return で名前を変えます"
                          : app->name_op == NAME_NEW_FILE ? "Return でファイルを作ります" : "Return でフォルダを作ります";
        palette_set_rows(app->box, NULL, 0, problem ? problem : doing);
    } else if (app->box_mode == BOX_LINE) {
        const document *doc = editor_document(app->tab->ed);
        const size_t lines = doc_line_of(doc, doc_length(doc)) + 1;
        size_t line, column;
        if (box_parse_line(text, &line, &column)) {
            snprintf(status, sizeof(status), "%zu 行 %zu 桁へ移動（全 %zu 行）", line > lines ? lines : line, column, lines);
        } else {
            snprintf(status, sizeof(status), "行番号を入力します（例: 120 または 120:5）。全 %zu 行", lines);
        }
        palette_set_rows(app->box, NULL, 0, status);
    } else if (app->box_mode == BOX_FILE) {
        const char *rows[100];
        const size_t total = finder_rank(app->box_files, text, app->box_rank, 100);
        app->box_ranked = total < 100 ? total : 100;
        for (size_t i = 0; i < app->box_ranked; ++i) rows[i] = finder_path(app->box_files, app->box_rank[i]);
        snprintf(status, sizeof(status), "%zu 件%s%s", total, total > app->box_ranked ? "（先頭の 100 件を表示）" : "",
                 app->box_truncated ? "（ファイルが多いため一部だけ列挙）" : "");
        palette_set_rows(app->box, rows, app->box_ranked, status);
    } else if (app->box_searched && strcmp(text, app->box_searched)) {
        palette_set_rows(app->box, (const char *const *)app->box_rows, app->box_count,
                         "Return で検索し直します");
    } else if (!app->box_searched) {
        palette_set_rows(app->box, NULL, 0, "Return で検索します（grep -rnIF。. で始まるフォルダは除く）");
    }
    free(text);
}

static const char *box_base(const app_state *app) { return app->box_root; }

/* The folder to look in: the open one, or the one holding this file. */
static char *box_find_root(app_state *app)
{
    const char *root = explorer_root(app->files);
    if (root) return strdup(root);
    if (!app->tab->file.path) return NULL;
    char *copy = strdup(app->tab->file.path);
    if (!copy) return NULL;
    char *slash = strrchr(copy, '/');
    if (!slash) {
        free(copy);
        return NULL;
    }
    if (slash == copy) slash[1] = '\0';
    else *slash = '\0';
    return copy;
}

void box_open_in(app_state *app, int mode, const char *root)
{
    if (tabs_busy(app)) return;
    if (mode != BOX_NAME) tree_focus_set(app, false);
    end_composition(app);
    dismiss(app);
    if (palette_shown(app->box)) box_close(app);
    char *phrase = mode == BOX_TEXT ? selected_phrase(app) : NULL;
    if (mode != BOX_LINE) {
        app->box_root = root ? strdup(root) : box_find_root(app);
        if (!app->box_root) {
            say(app, "フォルダを開くか、保存したファイルを開いてから使います");
            free(phrase);
            frame(app);
            return;
        }
    }
    app->box_mode = mode;
    palette_set_background(app->box, app->theme->popup | 0xff000000u);
    if (mode == BOX_FILE) {
        const double started = now_ms();
        app->box_files = finder_scan(app->box_root, BOX_FILE_LIMIT, &app->box_truncated);
        if (!app->box_files) {
            say(app, "フォルダを読めません");
            free(app->box_root);
            app->box_root = NULL;
            free(phrase);
            frame(app);
            return;
        }
        /* Only where the status line is shown anyway: it is a measurement. */
        if (app->settings.analysis) {
            snprintf(app->note, sizeof(app->note), "%zu 個のファイルを %.0f ms で列挙しました",
                     finder_count(app->box_files), now_ms() - started);
            app->note_revision = editor_document(app->tab->ed)->revision;
        }
    }
    palette_show(app->box, mode == BOX_LINE ? "行番号（120 または 120:5）"
                         : mode == BOX_FILE ? "ファイル名（空白で区切ると、すべてを含むものを探します）"
                                            : "フォルダ内を検索");
    if (phrase) palette_set_text(app->box, phrase);
    free(phrase);
    box_changed(app);
    frame(app);
}

static void box_open(app_state *app, int mode) { box_open_in(app, mode, NULL); }

/* Asks for a name: a new file or folder in a folder, or another name for one. */
void box_open_name(app_state *app, int op, const char *folder, const char *from, const char *initial)
{
    if (tabs_busy(app)) return;
    end_composition(app);
    dismiss(app);
    if (palette_shown(app->box)) box_close(app);
    app->box_mode = BOX_NAME;
    app->name_op = op;
    app->name_folder = strdup(folder);
    app->name_from = from ? strdup(from) : NULL;
    palette_set_background(app->box, app->theme->popup | 0xff000000u);
    palette_show(app->box, op == NAME_RENAME ? "新しい名前" : op == NAME_NEW_FILE ? "新しいファイルの名前" : "新しいフォルダの名前");
    if (initial) palette_set_text(app->box, initial);
    box_changed(app);
    frame(app);
}

static void box_show_hits(app_state *app, const char *status)
{
    palette_set_rows(app->box, (const char *const *)app->box_rows, app->box_count, status);
}

static void box_add_hit(app_state *app, const char *line)
{
    char path[PATH_MAX];
    size_t number;
    const char *text;
    if (app->box_count >= BOX_HIT_LIMIT || !finder_parse_hit(line, path, sizeof(path), &number, &text)) return;
    if (app->box_count == app->box_capacity) {
        const size_t capacity = app->box_capacity ? app->box_capacity * 2 : 64;
        char **rows = realloc(app->box_rows, capacity * sizeof(*rows));
        if (rows) app->box_rows = rows;
        char **paths = realloc(app->box_paths, capacity * sizeof(*paths));
        if (paths) app->box_paths = paths;
        size_t *lines = realloc(app->box_lines, capacity * sizeof(*lines));
        if (lines) app->box_lines = lines;
        if (!rows || !paths || !lines) return;
        app->box_capacity = capacity;
    }
    while (*text == ' ' || *text == '\t') ++text;
    size_t size = strlen(text);
    if (size > BOX_ROW_BYTES) {
        size = BOX_ROW_BYTES;
        while (size && ((unsigned char)text[size] & 0xc0) == 0x80) --size;
    }
    while (size && (text[size - 1] == '\r' || text[size - 1] == '\n')) --size;
    char *row = malloc(strlen(path) + size + 32);
    if (!row) return;
    const int prefix = snprintf(row, strlen(path) + 32, "%s:%zu  ", path, number);
    memcpy(row + prefix, text, size);
    row[prefix + (int)size] = '\0';
    app->box_rows[app->box_count] = row;
    app->box_paths[app->box_count] = strdup(path);
    app->box_lines[app->box_count] = number;
    ++app->box_count;
}

static void box_output(void *context, const char *bytes, size_t length)
{
    app_state *app = context;
    for (size_t i = 0; i < length; ++i) {
        if (bytes[i] == '\n') {
            if (!app->box_skipping) {
                app->box_partial[app->box_partial_length] = '\0';
                box_add_hit(app, app->box_partial);
            }
            app->box_partial_length = 0;
            app->box_skipping = false;
        } else if (app->box_partial_length + 1 < sizeof(app->box_partial)) {
            app->box_partial[app->box_partial_length++] = bytes[i];
        } else {
            app->box_skipping = true;
        }
    }
    if (app->box_count >= BOX_HIT_LIMIT) task_stop(app->box_job);
    if (palette_shown(app->box)) box_show_hits(app, "検索しています…（Esc で止めます）");
    frame(app);
}

static void box_done(void *context, pb_status status)
{
    app_state *app = context;
    char text[160];
    if (!palette_shown(app->box)) return;
    const double seconds = (now_ms() - app->box_started) / 1000;
    if (app->box_count >= BOX_HIT_LIMIT) {
        snprintf(text, sizeof(text), "%d 件で止めました（%.2f 秒）。語を足して絞ってください", BOX_HIT_LIMIT, seconds);
    } else if (status.signaled || status.code > 1) {
        snprintf(text, sizeof(text), "検索が失敗しました（終了コード %d）", status.code);
    } else {
        if (app->box_count) snprintf(text, sizeof(text), "%zu 件（%.2f 秒）。Return で開きます", app->box_count, seconds);
        else snprintf(text, sizeof(text), "見つかりません（%.2f 秒）", seconds);
    }
    box_show_hits(app, text);
    frame(app);
}

static void box_search(app_state *app, const char *query)
{
    task_destroy(app->box_job);
    app->box_job = NULL;
    box_forget_hits(app);
    app->box_partial_length = 0;
    app->box_skipping = false;
    size_t tops = 0;
    char **names = finder_top(app->box_root, &tops);
    if (!names || !tops) {
        finder_free_names(names, tops);
        palette_set_rows(app->box, NULL, 0, "検索するファイルがありません");
        return;
    }
    /* A query with no capital letter ignores case. */
    bool capital = false;
    for (const char *p = query; *p; ++p) capital |= *p >= 'A' && *p <= 'Z';
    const char *argv[12 + tops];
    size_t n = 0;
    argv[n++] = "/usr/bin/grep";
    argv[n++] = "-rnIF";
    if (!capital) argv[n++] = "-i";
    argv[n++] = "--exclude-dir=.?*";
    argv[n++] = "-m";
    argv[n++] = "50";
    argv[n++] = "-e";
    argv[n++] = query;
    argv[n++] = "--";
    for (size_t i = 0; i < tops; ++i) argv[n++] = names[i];
    argv[n] = NULL;
    app->box_searched = strdup(query);
    app->box_started = now_ms();
    static const char hint[] = "検索しています…（Esc で止めます）";
    palette_set_rows(app->box, NULL, 0, hint);
    const task_callbacks callbacks = {box_output, box_done, app};
    int os_error = 0;
    app->box_job = task_start(argv, app->box_root, &callbacks, &os_error);
    finder_free_names(names, tops);
    if (!app->box_job) palette_set_rows(app->box, NULL, 0, "grep を起動できません");
}

void box_accept(void *context, ptrdiff_t row)
{
    app_state *app = context;
    char *text = palette_copy_text(app->box);
    if (!text) return;
    if (app->box_mode == BOX_LINE) {
        size_t line, column;
        if (box_parse_line(text, &line, &column)) {
            const document *doc = editor_document(app->tab->ed);
            const size_t lines = doc_line_of(doc, doc_length(doc)) + 1;
            editor_go_to(app->tab->ed, line > lines ? lines : line, column);
            app->panel_active = false;
            box_close(app);
            edited(app);
        }
    } else if (app->box_mode == BOX_NAME) {
        if (!name_problem(app, text)) {
            const int op = app->name_op;
            char *folder = strdup(app->name_folder), *from = app->name_from ? strdup(app->name_from) : NULL;
            box_close(app);
            if (folder) name_commit(app, op, folder, from, text);
            free(folder);
            free(from);
        }
    } else if (app->box_mode == BOX_FILE) {
        if (row >= 0 && (size_t)row < app->box_ranked) {
            char path[PATH_MAX];
            snprintf(path, sizeof(path), "%s/%s", box_base(app), finder_path(app->box_files, app->box_rank[row]));
            box_close(app);
            open_path(app, path);
        }
    } else if (*text && !(app->box_searched && !strcmp(text, app->box_searched) && row >= 0)) {
        box_search(app, text);
    } else if (row >= 0 && (size_t)row < app->box_count) {
        char path[PATH_MAX];
        const size_t line = app->box_lines[row];
        snprintf(path, sizeof(path), "%s/%s", box_base(app), app->box_paths[row]);
        box_close(app);
        open_path(app, path);
        editor_go_to(app->tab->ed, line, 1);
        app->panel_active = false;
        edited(app);
    }
    free(text);
}

void menu_go_to_line(void *context) { box_open(context, BOX_LINE); }
void menu_open_file(void *context) { box_open(context, BOX_FILE); }
void menu_search_folder(void *context) { box_open(context, BOX_TEXT); }

void paint_box(app_state *app, palette_rect area)
{
    const size_t shown = palette_visible(app->box);
    const char *status = palette_status(app->box);
    row_item items[11];
    size_t count = 0;
    for (size_t i = 0; i < shown; ++i) {
        const size_t index = palette_first(app->box) + i;
        items[count++] = (row_item){.text = palette_row(app->box, index), .color = app->theme->foreground,
                                    .background = (ptrdiff_t)index == palette_selected(app->box)
                                                      ? app->theme->popup_selected : 0};
    }
    if (*status) items[count++] = (row_item){.text = status, .color = app->theme->dim};
    rows_paint(app->list_painter, app->surface, (uisurface_rect){area.x, area.y, area.width, area.height}, 0,
               items, count, app->theme->popup);
}
