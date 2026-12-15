#include "app_state.h"
#include "app_services.h"

/* The language server, the check after saving, completion, definitions and formatting: what the editor asks of the compiler and what it does with the answers. */

bool analysable(const app_state *app)
{
    return app->settings.analysis && app->tab->file.path && is_reml(app) && doc_length(editor_document(app->tab->ed)) <= ANALYSIS_LIMIT;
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
    libcocoa_watch_cancel(app->change_timer);
    app->change_timer = NULL;
    /* A composition ends in another change, which schedules again. */
    if (!editor_document(app->tab->ed)->composing && analysable(app)) send_text(app);
}

/* Sends edits to the server once typing pauses. */
void schedule_analysis(app_state *app)
{
    const document *doc = editor_document(app->tab->ed);
    if (doc->composing || doc->text_version == app->tab->seen_version) return;
    app->tab->seen_version = doc->text_version;
    problems_clear_check(app->tab->found); /* It was about the saved text. */
    if (!app->server || !analysable(app)) return;
    libcocoa_watch_cancel(app->change_timer);
    app->change_timer = libcocoa_watch_after(CHANGE_DELAY, change_settled, app);
}

static void server_diagnostics(void *context, const lsp_diagnostic *list, size_t count)
{
    app_state *app = context;
    problems_set_server(app->tab->found, list, count, editor_document(app->tab->ed));
    frame(app);
}

static void server_completion(void *context, const lsp_item *items, size_t count)
{
    app_state *app = context;
    if (!app->suggest_waiting) return;
    app->suggest_waiting = false;
    completion_add(app->suggest, items, count);
    completion_update(app->suggest, editor_document(app->tab->ed), false);
    frame(app);
}

static void server_stopped(void *context, const char *reason)
{
    app_state *app = context;
    app->server_failed = true;
    app->suggest_waiting = false;
    fprintf(stderr, "reml-ide: %s\n", reason);
    frame(app);
}

void say(app_state *app, const char *what)
{
    snprintf(app->note, sizeof(app->note), "%s", what);
    app->note_revision = editor_document(app->tab->ed)->revision;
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
    frame(app);
}

static void server_definition(void *context, const lsp_range *where)
{
    app_state *app = context;
    const document *doc = editor_document(app->tab->ed);
    if (doc->composing || doc->text_version != app->asked_version) return;
    if (!where) {
        say(app, "定義が見つかりません（同じファイルの中だけを探します）");
        frame(app);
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
    app->panel_active = false;
    say(app, "定義へ移動しました（⌃⌘- で戻ります）");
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
    frame(app);
}

/* Tells the server about the document now in the editor. */
void analyse_document(app_state *app)
{
    /* The server answers anew. What the check found stays with the tab. */
    problems_set_server(app->tab->found, NULL, 0, editor_document(app->tab->ed));
    dismiss(app);
    libcocoa_watch_cancel(app->change_timer);
    app->change_timer = NULL;
    app->tab->seen_version = editor_document(app->tab->ed)->text_version;
    if (!analysable(app)) {
        lsp_close_document(app->server);
        return;
    }
    if (!app->server && !app->server_failed) {
        const char *const argv[] = {tool_server(app), "--lsp", "--stdio", NULL};
        const lsp_callbacks callbacks = {.diagnostics = server_diagnostics, .completion = server_completion,
            .definition = server_definition, .hover = server_hover, .formatting = server_formatting, .stopped = server_stopped,
            .context = app};
        int error = 0;
        app->server = lsp_start(argv, explorer_root(app->files), &callbacks, &error);
        if (!app->server) {
            app->server_failed = true;
            fprintf(stderr, "reml-ide: cannot start %s: %s\n", tool_server(app), strerror(error));
        }
    }
    size_t length;
    char *text = editor_copy_text(app->tab->ed, &length);
    if (text) lsp_open(app->server, app->tab->file.path, text, length);
    free(text);
}

void start_analysis(app_state *app)
{
    app->server_failed = false; /* Turning it on again also restarts a crashed server. */
    analyse_document(app);
    if (!editor_modified(app->tab->ed)) check_saved(app); /* The check reads the disk. */
}

void stop_analysis(app_state *app)
{
    libcocoa_watch_cancel(app->change_timer);
    app->change_timer = NULL;
    dismiss(app);
    lsp_destroy(app->server);
    app->server = NULL;
    app->server_failed = false;
    task_destroy(app->checker);
    app->checker = NULL;
    free(app->checker_output);
    app->checker_output = NULL;
    app->checker_length = 0;
    for (size_t i = 0; i < tabs_count(app->tabs); ++i) problems_clear(tabs_at(app->tabs, i)->found);
}

bool analysing(void *context) { return ((const app_state *)context)->settings.analysis; }

/* Opens the completion list and asks the server for more. */
void suggest(app_state *app)
{
    end_composition(app);
    app->panel_active = false;
    app->popup_first = 0;
    const document *doc = editor_document(app->tab->ed);
    if (!completion_begin(app->suggest, doc)) return;
    app->suggest_waiting = false;
    if (lsp_alive(app->server) && analysable(app)) {
        const size_t caret = (size_t)doc->selection.cursor, line = doc_line_of(doc, caret);
        const size_t start = doc_line_start(doc, line);
        char *text = malloc(caret - start + 1);
        if (text) {
            doc_visible_copy(doc, start, caret, text);
            const lsp_position position = {(uint32_t)line, lsp_character_of(text, caret - start)};
            free(text);
            libcocoa_watch_cancel(app->change_timer);
            app->change_timer = NULL;
            send_text(app);
            app->suggest_waiting = true;
            lsp_complete(app->server, position);
        }
    }
    completion_update(app->suggest, doc, app->suggest_waiting);
    frame(app);
}

void accept_suggestion(app_state *app)
{
    app->suggest_waiting = false;
    completion_accept(app->suggest, app->tab->ed);
    edited(app);
}

/* Readies a request about the text as it is now. False, saying why, when the
 * server cannot be asked. */
static bool ready_to_ask(app_state *app)
{
    end_composition(app);
    dismiss(app);
    app->panel_active = false;
    if (!lsp_alive(app->server) || !analysable(app)) {
        say(app, "言語サーバーは、保存した .reml のファイルで解析がオンのときに使えます");
        frame(app);
        return false;
    }
    if (app->change_timer) { /* Typing the server has not been told about. */
        libcocoa_watch_cancel(app->change_timer);
        app->change_timer = NULL;
        send_text(app);
    }
    app->asked_version = editor_document(app->tab->ed)->text_version;
    return true;
}

void show_type_info(app_state *app)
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

void go_to_definition(app_state *app)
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
    frame(app);
}

static void go_back(app_state *app)
{
    if (!app->tab->has_back) return;
    end_composition(app);
    dismiss(app);
    app->panel_active = false;
    app->tab->has_back = false;
    editor_set_view(app->tab->ed, app->tab->back);
    edited(app);
}

void format_document(app_state *app)
{
    if (!ready_to_ask(app)) return;
    say(app, "整形しています…");
    lsp_format(app->server, app->settings.indent_width);
    frame(app);
}

void menu_definition(void *context) { go_to_definition(context); }

void menu_back(void *context) { go_back(context); }

void menu_format(void *context) { format_document(context); }

bool can_ask(void *context)
{
    const app_state *app = context;
    return lsp_alive(app->server) && analysable(app);
}

bool can_go_back(void *context) { return ((const app_state *)context)->tab->has_back; }

/* Where the completion list goes: below the caret, or above near the end. */
uisurface_rect popup_area(app_state *app, uisurface_rect within)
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

void paint_popup(app_state *app)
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

void menu_suggest(void *context) { suggest(context); }
