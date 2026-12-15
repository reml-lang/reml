#include "app_state.h"
#include "app_services.h"

/* Tabs, opening and saving files, the dialogs they ask, and the programs that run on a file. */

static void report_failure(app_state *app, const char *what, file_status status)
{
    const char *reason = status == FILE_NOT_TEXT ? "UTF-8 のテキストファイルではありません。" :
        status == FILE_TOO_LARGE ? "ファイルが大きすぎます（上限 256 MB）。" :
        status == FILE_NO_MEMORY ? "メモリが足りません。" : strerror(app->tab->file.error);
    static const char *const buttons[] = {"OK"};
    ask(app, what, reason, buttons, 1);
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
    style_editor(app, ed);
    editor_set_line_numbers(ed, app->settings.line_numbers);
    editor_set_indent(ed, app->settings.indent_width);
    editor_set_auto_indent(ed, app->settings.auto_indent);
    keys_prepare_editor(app, ed);
    editor_on_ime_edit(ed, ime_edited, app);
    problems_set_colors(found, app->theme->error, app->theme->warning);
    if (app->settings.highlight) {
        added->colors = highlight_create(ed);
        if (added->colors) {
            highlight_set_colors(added->colors, app->theme->tokens);
            editor_set_highlighter(ed, highlight_line, added->colors);
            editor_set_quoted(ed, highlight_quoted, added->colors);
        }
    }
    return added;
}

/* Tabs stay put while a sheet or an alert is about one of them. */
bool tabs_busy(const app_state *app) { return app->dialog || app->asking; }

bool activate(app_state *app, tab *which)
{
    if (which == app->tab) return true;
    if (tabs_busy(app)) return false;
    end_composition(app);
    dismiss(app);
    editor_set_focused(app->tab->ed, false);
    editor_set_search(app->tab->ed, NULL, 0, 0);
    tabs_activate(app->tabs, which);
    app->tab = which;
    show_document(app);
    return true;
}

/* Closes the active tab without asking. One tab always remains. */
static void remove_tab(app_state *app)
{
    end_composition(app);
    dismiss(app);
    if (tabs_count(app->tabs) == 1 && !new_tab(app)) return;
    tabs_close(app->tabs, app->tab);
    app->tab = tabs_active(app->tabs);
    show_document(app);
}

/* Shows the file in its tab, making one unless the active tab is blank. */
void open_path(app_state *app, const char *path)
{
    if (tabs_busy(app)) return;
    char resolved[PATH_MAX];
    tab *open = realpath(path, resolved) ? tabs_find(app->tabs, resolved) : NULL;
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
        if (reuse) document_changed(app);
        else activate(app, target);
    }
    free(text);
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
    frame(app);
}

static void job_done(void *context, pb_status status)
{
    app_state *app = context;
    char summary[128];
    snprintf(summary, sizeof(summary), "%s[%s %d、%.1f 秒]\n", app->filter.column ? "\n" : "",
             status.signaled ? "停止: シグナル" : "終了コード", status.code,
             (now_ms() - app->job_started) / 1000);
    panel_write(app, summary);
    frame(app);
    if (app->run_test) {
        size_t length;
        char *text = editor_copy_text(app->panel, &length);
        if (text) fwrite(text, 1, length, stdout);
        free(text);
        fflush(stdout);
        app->quit_confirmed = true;
        libcocoa_application_terminate(NULL);
    }
}

void start_job(app_state *app, bool check)
{
    task_destroy(app->job);
    app->job = NULL;
    app->filter = (output_filter){0};
    app->panel_shown = true;
    app->panel_active = false;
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
    const task_callbacks callbacks = {job_output, job_done, app};
    int error = 0;
    app->job_started = now_ms();
    app->job = task_start(check ? verify : run, directory, &callbacks, &error);
    if (!app->job) {
        char message[PATH_MAX + 256];
        snprintf(message, sizeof(message),
                 "reml を起動できません: %s\n%s\n環境変数 REML_CLI で実行ファイルを指定できます。\n",
                 strerror(error), tool);
        panel_write(app, message);
    }
    frame(app);
}

void perform(app_state *app, next_action action)
{
    switch (action) {
    case THEN_CLOSE_TAB:
        if (app->tab == app->saving) remove_tab(app);
        break;
    case THEN_QUIT:
        app->quit_confirmed = true;
        libcocoa_application_terminate(NULL);
        break;
    case THEN_RUN: if (app->tab->file.path) start_job(app, false); break;
    case THEN_CHECK: if (app->tab->file.path) start_job(app, true); break;
    case THEN_NOTHING: break;
    }
}

static void perform_queued(void *context)
{
    app_state *app = context;
    const next_action action = app->queued;
    app->queued = THEN_NOTHING;
    /* Saving one document leaves the others to ask about. */
    if (action != THEN_QUIT || settle_all(app)) perform(app, action);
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
        struct stat info;
        const bool removed = stat(app->tab->file.path, &info) != 0;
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
    app->tab->notice = DISK_SAME;
    app->tab->disk = (disk_memory){0};
    watcher_set_file(app->watch, app->tab->file.path);
    check_saved(app);
    frame(app);
    return true;
}

static void dialog_done(filedialogbridge_request *request, const filedialogbridge_result *result, void *context)
{
    app_state *app = context;
    const next_action after = app->after_dialog;
    app->dialog = NULL;
    app->after_dialog = THEN_NOTHING;
    if (result->status == FILEDIALOGBRIDGE_FAILED) {
        static const char *const buttons[] = {"OK"};
        ask(app, "ダイアログを表示できません", filedialogbridge_error_message(result->error), buttons, 1);
    }
    const bool selected = result->status == FILEDIALOGBRIDGE_SELECTED && result->path_count;
    if (selected && app->dialog_kind == FILEDIALOGBRIDGE_OPEN) {
        open_path(app, result->paths[0]);
    } else if (selected && app->dialog_kind == FILEDIALOGBRIDGE_OPEN_FOLDER) {
        if (explorer_set_root(app->files, result->paths[0])) {
            app->tree_shown = true;
            app->tree_scroll = app->tree_scroll_x = 0;
            show_in_tree(app);
            relayout(app);
        }
    } else if (selected) {
        end_composition(app);
        size_t length;
        char *text = editor_copy_text(app->tab->ed, &length);
        const file_status status = text ? file_save_as(&app->tab->file, result->paths[0], text, length) : FILE_NO_MEMORY;
        free(text);
        if (status != FILE_OK) {
            report_failure(app, "保存できません", status);
        } else {
            editor_mark_saved(app->tab->ed);
            /* Another tab of the file just written over has nothing to keep. */
            for (size_t i = 0; i < tabs_count(app->tabs); ++i) {
                tab *other = tabs_at(app->tabs, i);
                if (other != app->tab && other->file.path && !strcmp(other->file.path, app->tab->file.path) &&
                    !editor_modified(other->ed)) {
                    tabs_close(app->tabs, other);
                    break;
                }
            }
            explorer_refresh(app->files);
            document_changed(app);
            check_saved(app);
            app->queued = after; /* After the sheet has gone away. */
            libcocoa_enqueue_main(perform_queued, app);
        }
    }
    filedialogbridge_destroy(request);
    schedule_disk(app);
}

void show_dialog(app_state *app, filedialogbridge_kind kind, next_action after)
{
    if (app->dialog) return;
    const char *name = file_name(&app->tab->file);
    char directory[1024] = "";
    if (name) { /* Start where the current file is. */
        snprintf(directory, sizeof(directory), "%.*s", (int)(name - app->tab->file.path), app->tab->file.path);
    }
    const filedialogbridge_options options = {
        .kind = kind, .initial_directory = name ? directory : NULL,
        .default_filename = kind == FILEDIALOGBRIDGE_SAVE ? (name ? name : "main.reml") : NULL};
    app->after_dialog = after;
    app->dialog_kind = kind;
    if (filedialogbridge_macos_start(wh_macos_window(app->window), &options, dialog_done, app,
                                     &app->dialog) != FILEDIALOGBRIDGE_OK) {
        app->after_dialog = THEN_NOTHING;
    }
}

/* Asks about the active tab's unsaved changes. Returns true when it may be
 * left behind. Choosing to save an untitled document continues from the save
 * dialog with the given action. */
static bool settle_changes(app_state *app, next_action action)
{
    if (!editor_modified(app->tab->ed)) return true;
    static const char *const buttons[] = {"保存", "キャンセル", "保存しない"};
    char message[1200];
    snprintf(message, sizeof(message), "「%s」の変更を保存しますか？",
             file_name(&app->tab->file) ? file_name(&app->tab->file) : "無題");
    const long choice = ask(app, message, "保存しない場合、変更は失われます。", buttons, 3);
    if (choice == 0) return save(app, action);
    if (choice != 2) return false;
    app->tab->discard = true;
    return true;
}

/* Asks about each edited document in turn, showing it. */
bool settle_all(app_state *app)
{
    if (app->dialog) return false;
    end_composition(app);
    for (size_t i = 0; i < tabs_count(app->tabs); ++i) {
        tab *one = tabs_at(app->tabs, i);
        if (one->discard || !editor_modified(one->ed)) continue;
        if (!activate(app, one) || !settle_changes(app, THEN_QUIT)) return false;
    }
    return true;
}

/* Quitting asks again about what an earlier attempt left unanswered. */
bool may_quit(app_state *app)
{
    for (size_t i = 0; i < tabs_count(app->tabs); ++i) tabs_at(app->tabs, i)->discard = false;
    app->kept_active = app->tab; /* Asking shows other tabs. */
    return settle_all(app);
}

/* Closing a tab behind the active one leaves what is shown where it is. */
void close_tab(app_state *app, tab *which)
{
    if (tabs_busy(app)) return;
    tab *shown = app->tab;
    if (which != shown && !editor_modified(which->ed)) {
        tabs_close(app->tabs, which);
        frame(app);
        return;
    }
    if (!activate(app, which)) return; /* Asking shows what is asked about. */
    end_composition(app);
    app->saving = app->tab;
    if (!settle_changes(app, THEN_CLOSE_TAB)) return;
    remove_tab(app);
    if (shown != which) activate(app, shown);
}

libcocoa_termination_decision may_terminate(void *context)
{
    app_state *app = context;
    if (!app->quit_confirmed && !may_quit(app)) return LIBCOCOA_TERMINATE_CANCEL;
    /* After the questions, so that what was not to be saved is not kept. */
    keep_now(app, true);
#ifdef IDE_GAME_PREVIEW
    preview_close(app);
#endif
    session_close(app->keep);
    app->keep = NULL;
    libcocoa_watch_cancel(app->blink_timer);
    app->blink_timer = NULL;
    app->focused = false;
    task_destroy(app->job); /* Do not leave commands running. */
    task_destroy(app->box_job);
    app->box_job = NULL;
    task_destroy(app->checker);
    lsp_destroy(app->server);
    app->job = app->checker = NULL;
    app->server = NULL;
    return LIBCOCOA_TERMINATE_NOW;
}

void menu_new(void *context)
{
    app_state *app = context;
    tree_focus_set(app, false);
    if (tabs_busy(app)) return;
    end_composition(app);
    tab *added = new_tab(app);
    if (added) activate(app, added);
}

void menu_open(void *context)
{
    app_state *app = context;
    tree_focus_set(app, false);
    end_composition(app);
    show_dialog(app, FILEDIALOGBRIDGE_OPEN, THEN_NOTHING);
}

void menu_close_tab(void *context)
{
    app_state *app = context;
    /* With the settings window in front, Command-W closes that. */
    if (!settings_window_close_if_key(app->preferences)) close_tab(app, app->tab);
}

void menu_next_tab(void *context)
{
    app_state *app = context;
    tree_focus_set(app, false);
    activate(app, tabs_next(app->tabs, 1));
}

void menu_previous_tab(void *context)
{
    app_state *app = context;
    tree_focus_set(app, false);
    activate(app, tabs_next(app->tabs, -1));
}

void menu_save(void *context)
{
    app_state *app = context;
    if (!app->dialog) save(app, THEN_NOTHING);
}

void menu_save_as(void *context)
{
    app_state *app = context;
    end_composition(app);
    show_dialog(app, FILEDIALOGBRIDGE_SAVE, THEN_NOTHING);
}

/* The tools read the file, so it is saved first. */
static void build_command(app_state *app, next_action action)
{
    if (app->dialog) return;
    end_composition(app);
    if ((!app->tab->file.path || editor_modified(app->tab->ed)) && !save(app, action)) return;
    perform(app, action);
}

void menu_run(void *context) { build_command(context, THEN_RUN); }

void menu_check(void *context) { build_command(context, THEN_CHECK); }

void menu_stop(void *context) { task_stop(((app_state *)context)->job); }

bool can_stop(void *context) { return task_running(((app_state *)context)->job); }

void menu_toggle_panel(void *context)
{
    app_state *app = context;
    app->panel_shown = !app->panel_shown;
    app->panel_active = false;
    relayout(app);
}

void menu_open_folder(void *context)
{
    app_state *app = context;
    end_composition(app);
    show_dialog(app, FILEDIALOGBRIDGE_OPEN_FOLDER, THEN_NOTHING);
}

static void checker_output(void *context, const char *bytes, size_t length)
{
    app_state *app = context;
    char *grown = realloc(app->checker_output, app->checker_length + 3 * length + 257);
    if (!grown) return;
    app->checker_output = grown;
    app->checker_length += output_filter_feed(&app->checker_filter, bytes, length,
                                              grown + app->checker_length);
    grown[app->checker_length] = '\0';
}

static void checker_done(void *context, pb_status status)
{
    app_state *app = context;
    (void)status;
    /* The result is about the text that was saved. */
    if (app->checker_output && app->checker_version == editor_document(app->tab->ed)->text_version) {
        problems_set_check(app->tab->found, app->checker_output, app->tab->file.path, editor_document(app->tab->ed));
        frame(app);
    }
}

/* Looks for type errors, which the language server does not report. */
void check_saved(app_state *app)
{
    task_destroy(app->checker);
    app->checker = NULL;
    app->checker_length = 0;
    app->checker_filter = (output_filter){0};
    if (app->checker_output) app->checker_output[0] = '\0';
    problems_clear_check(app->tab->found);
    if (!analysable(app)) return;
    const char *const argv[] = {tool_reml(app), "check", "--output", "human", app->tab->file.path, NULL};
    const task_callbacks callbacks = {checker_output, checker_done, app};
    app->checker_version = editor_document(app->tab->ed)->text_version;
    app->checker = task_start(argv, explorer_root(app->files), &callbacks, NULL);
}
