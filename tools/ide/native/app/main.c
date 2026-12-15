#include "app_state.h"
#include "app_services.h"

double now_ms(void)
{
    struct timespec time;
    clock_gettime(CLOCK_MONOTONIC, &time);
    return (double)time.tv_sec * 1000 + (double)time.tv_nsec / 1e6;
}



void frame(app_state *app);
/* Writes the open tabs and unsaved text now. */
void keep_now(app_state *app, bool quitting);

void schedule_analysis(app_state *app);
void schedule_disk(app_state *app);

void blink(void *context);

/* Closes the completion list and forgets a pending answer. */
void dismiss(app_state *app)
{
    completion_close(app->suggest);
    app->suggest_waiting = false;
}

void edited(app_state *app);

static void apply_search_highlight(app_state *app)
{
    size_t length = 0;
    unsigned flags = 0;
    const char *needle = search_query(app->find, &length, &flags);
    editor_set_search(app->tab->ed, needle, findbar_shown(app->bar) ? length : 0, flags);
}

void hold_caret(app_state *app, bool restart);

/* Turns the window to the active tab's document. */
void show_document(app_state *app)
{
    task_destroy(app->checker);
    app->checker = NULL;
    app->find_message[0] = '\0';
    app->panel_active = false;
    watcher_set_file(app->watch, app->tab->file.path);
    app->file_changed = app->tab->file.path != NULL; /* It may have changed since it was read. */
    editor_set_focused(app->tab->ed, app->focused && !app->tree_focus);
    search_forget(app->find);
    apply_search_highlight(app);
    show_in_tree(app);
    analyse_document(app);
    if (app->ime) ime_context_notify_text_changed(app->ime);
    hold_caret(app, true);
    keys_document_changed(app);
    relayout(app);
}

/* After the active tab was given another file. */
void document_changed(app_state *app)
{
    app->tab->notice = DISK_SAME;
    app->tab->disk = (disk_memory){0};
    show_document(app);
}

/* Colours the output panel by what each line reports. */
static size_t panel_colors(void *context, size_t start, const char *text, size_t length,
                           dr_span *spans, size_t capacity)
{
    const app_state *app = context;
    (void)start;
    size_t at = 0;
    while (at < length && text[at] == ' ') ++at;
    const char *rest = text + at;
    const size_t left = length - at;
    uint32_t color = 0;
    if (left >= 6 && !strncmp(rest, "error:", 6)) color = app->theme->error;
    else if (left >= 8 && !strncmp(rest, "warning:", 8)) color = app->theme->warning;
    else if (left >= 4 && !strncmp(rest, "--> ", 4)) color = app->theme->location;
    else if (left >= 2 && (!strncmp(rest, "$ ", 2) || rest[0] == '[')) color = app->theme->dim;
    if (!color || !capacity || !length) return 0;
    spans[0] = (dr_span){0, (uint32_t)length, color};
    return 1;
}

void ime_edited(void *context)
{
    app_state *app = context;
    app->panel_active = false;
    if (completion_open(app->suggest)) {
        completion_update(app->suggest, editor_document(app->tab->ed), app->suggest_waiting);
    }
    frame(app);
}

/* Alerts run the main queue, so file changes wait until they are answered. */
long ask(app_state *app, const char *title, const char *detail, const char *const *buttons, size_t count)
{
    ++app->asking;
    const long choice = libcocoa_alert_choose(title, detail, buttons, count);
    --app->asking;
    schedule_disk(app);
    return choice;
}

/* Application-side edits tell the IME, then repaint. */
void edited(app_state *app)
{
    ime_context_notify_text_changed(app->ime);
    frame(app);
}


void style_editor(app_state *app, editor *ed);
void ime_edited(void *context);

void show_dialog(app_state *app, filedialogbridge_kind kind, next_action after);

bool settle_all(app_state *app);

/* The file list's commands, defined with the rest of its code below. */
void menu_tree_new_file(void *context);
void menu_focus_tree(void *context);
void menu_tree_new_folder(void *context);
void menu_tree_rename(void *context);
void menu_tree_cut(void *context);
void menu_tree_copy(void *context);
void menu_tree_paste(void *context);
void menu_tree_duplicate(void *context);
void menu_tree_delete(void *context);
void menu_tree_copy_path(void *context);
void menu_tree_copy_relative(void *context);
void menu_tree_reveal(void *context);
void menu_tree_search(void *context);
bool can_tree_item(void *context);
bool can_tree_paste(void *context);

/* Ends a measuring or checking run without asking about changes. */
void shutdown_app(void *context) { perform(context, THEN_QUIT); }

static void ask_to_quit(void *context)
{
    app_state *app = context;
    if (may_quit(app)) perform(app, THEN_QUIT);
}

static void window_event(wh_window *window, const wh_event *event, void *context)
{
    if (event->kind != WH_CLOSE_REQUESTED) return;
    wh_window_resolve_close(window, event->state.pending_close, WH_CLOSE_CANCEL);
    libcocoa_enqueue_main(ask_to_quit, context);
}

bool write_png(uisurface *surface, const char *path);

static void fail(const char *what)
{
    fprintf(stderr, "reml-ide: could not create the %s\n", what);
    exit(EXIT_FAILURE);
}

static tab *restored_tab(void *context) { return new_tab(context); }

/* Brings back the tabs and unsaved text of an earlier start. */
static bool restore_session(app_state *app, const char *asked_folder)
{
    if (!app->settings_domain) return false; /* Measuring and checking runs. */
    char directory[PATH_MAX];
    const char *chosen = getenv("REML_IDE_STATE"), *home = getenv("HOME");
    if (chosen && *chosen) {
        snprintf(directory, sizeof(directory), "%s", chosen);
    } else if (home && *home) {
        snprintf(directory, sizeof(directory), "%s/Library/Application Support/%s", home, app->settings_domain);
    } else {
        return false;
    }
    app->keep = session_open(directory);
    if (!app->keep) {
        app->keep_failed = true;
        return false;
    }
    tab *blank = app->tab;
    char *folder = NULL;
    const bool made = session_restore(app->keep, app->tabs, restored_tab, app, asked_folder, &folder) > 0;
    if (made) {
        tabs_close(app->tabs, blank);
        app->tab = tabs_active(app->tabs);
    }
    if (folder && !asked_folder && explorer_set_root(app->files, folder)) {
        app->tree_shown = true;
        watch_tree(app);
    }
    const bool changed = made || app->tree_shown;
    free(folder);
    return changed;
}

static void start(void *context)
{
    app_state *app = context;
    const wh_window_options options = {.title = "Reml IDE", .width = 960, .height = 640,
                                       .handler = window_event, .userdata = app};
    if (wh_context_create(&app->host) != WH_OK ||
        wh_window_create(app->host, &options, &app->window) != WH_OK) fail("window");

    /* The window comes back where and as big as it was left. Measuring runs, which
     * are not stored, keep the default. */
    if (app->settings_domain) libcocoa_window_set_frame_autosave_name(wh_macos_window(app->window), "reml-ide-main");

    /* The application exists now, so the chosen appearance can take effect. */
    apply_appearance(app);
    libcocoa_application_observe_appearance(appearance_changed, app);

    app->surface = uisurface_create();
    const uisurface_macos_options surface_options = {
        .background_rgb = app->theme->background & 0xffffff, .redraw = redraw, .context = app};
    if (!app->surface || uisurface_macos_attach(app->surface, wh_macos_content_view(app->window),
                                                &surface_options) != UISURFACE_OK) fail("surface");

    static const wh_input_callbacks callbacks = {on_key, on_command, on_pointer, on_scroll, on_focus};
    if (wh_input_create(app->window, &callbacks, app, &app->input) != WH_OK) fail("input view");

    const ime_client client = {
        .struct_size = sizeof(ime_client), .userdata = app, .get_document_info = input_document,
        .get_text = input_text, .apply_transaction = input_apply, .get_text_rect = input_rect,
        .hit_test = input_hit, .input_purpose = IME_INPUT_TEXT};
    ime_macos_input_ref text_client = {0};
    if (ime_runtime_create(NULL, &app->runtime) != IME_OK ||
        ime_macos_attach(app->runtime, wh_macos_content_view(app->window), &app->ime_surface) != IME_OK ||
        ime_context_create(app->ime_surface, &client, &app->ime) != IME_OK ||
        ime_macos_bind(app->ime, wh_macos_input_view(app->input), &text_client) != IME_OK) fail("input method");
    wh_macos_input_set_text_client(app->input, text_client);
    apply_key_repeat(app);
    app->text_client = text_client;

    app->watch_source = libcocoa_watch_readable(watcher_descriptor(app->watch), disk_events, app);
    if (!app->watch_source) fail("file watcher");

    /* Added after the input view, so that the fields are above it. */
    static const findbar_actions actions = {find_changed, find_step, find_replace, find_replace_all, find_close};
    app->bar = findbar_create(wh_macos_content_view(app->window), &actions, app);
    if (!app->bar) fail("search fields");
    static const palette_actions box_actions = {box_changed, box_accept, box_close, box_moved};
    app->box = palette_create(wh_macos_content_view(app->window), &box_actions, app);
    if (!app->box) fail("input box");

#ifdef IDE_GAME_PREVIEW
    if (app->preview_test || app->preview_requested) preview_open(app);
#endif
    install_menus(app);
    libcocoa_application_set_termination_callback(may_terminate, app);
    if (!app->window_snapshot) {
        wh_window_set_shown(app->window, true);
        wh_window_request_focus(app->window);
        libcocoa_application_activate();
        wh_input_take_focus(app->input);
    }
    struct stat info;
    char folder[PATH_MAX];
    const bool asks_folder = app->open_at_start && !stat(app->open_at_start, &info) && S_ISDIR(info.st_mode) &&
                             realpath(app->open_at_start, folder);
    const bool restored = restore_session(app, asks_folder ? folder : NULL);
    if (asks_folder) {
        if (explorer_set_root(app->files, folder)) {
            app->tree_shown = true;
            watch_tree(app);
        }
    } else if (app->open_at_start) {
        open_path(app, app->open_at_start);
    }
    keys_settings_changed(app);
    if (restored) show_document(app);
    else frame(app);
    keep_now(app, false); /* What was taken over is kept here before anything. */
    if (app->run_test && app->tab->file.path) start_job(app, !strcmp(app->run_test, "check"));
    libcocoa_enqueue_main(first_frame, app);
}

int main(int argc, char **argv)
{
    static app_state app;
    const char *snapshot_path = NULL, *path = NULL;
    int lines = 0;
    bool plain = false, unnumbered = false;
    for (int i = 1; i < argc; ++i) {
        const bool option = !strncmp(argv[i], "--", 2) && i + 1 < argc;
        if (!option) {
            path = argv[i];
            continue;
        }
        const char *name = argv[i], *value = argv[++i];
        if (!strcmp(name, "--bench")) app.bench_total = atoi(value);
        else if (!strcmp(name, "--pace")) app.bench_pace_ms = atoi(value);
        else if (!strcmp(name, "--lines")) lines = atoi(value);
        else if (!strcmp(name, "--snapshot")) snapshot_path = value;
        else if (!strcmp(name, "--type-test")) app.type_test = atoi(value) != 0;
#ifdef IDE_GAME_PREVIEW
        else if (!strcmp(name, "--game-preview")) {
            app.preview_test = !strcmp(value, "test");
            app.preview_requested = !strcmp(value, "1");
        }
#endif
        else if (!strcmp(name, "--run-test")) app.run_test = value;
        else if (!strcmp(name, "--highlight")) plain = !atoi(value);
        else if (!strcmp(name, "--line-numbers")) unnumbered = !atoi(value);
        else if (!strcmp(name, "--window-snapshot")) app.window_snapshot = value;
        else if (!strcmp(name, "--select")) app.snap_select = strdup(value);
        else if (!strcmp(name, "--focus")) app.snap_focus = atoi(value) != 0;
    }
    if (app.bench_total < 0 || app.bench_total > 100000 || lines < 0 || lines > 1000000) return EXIT_FAILURE;

    /* Measuring and checking runs start from the sample text. */
    char *text = app.bench_total || app.type_test || snapshot_path ? initial_text(lines) : NULL;
    app.panel = editor_create("", 0);
    app.tabs = tabs_create();
    if (!app.panel || !app.tabs) fail("editor");
    editor_set_read_only(app.panel, theme_get(0, true)->panel);
    editor_set_highlighter(app.panel, panel_colors, &app);
    app.settings = settings_default();
#ifdef IDE_GAME_PREVIEW
    const bool preview_test = app.preview_test;
#else
    const bool preview_test = false;
#endif
    if (!preview_test && !app.bench_total && !app.type_test && !app.run_test && !snapshot_path && !app.window_snapshot) {
        const char *domain = getenv("REML_IDE_SETTINGS");
        app.settings_domain = domain && *domain ? domain : "dev.reml.ide.native";
        app.settings = settings_load(app.settings_domain);
        apply_tools(&app);
    } else {
        app.settings.mode = MODE_DARK; /* Comparable measurements and pictures. */
    }
    app.theme = theme_get(app.settings.theme, true);
    if (plain) app.settings.highlight = false;
    if (unnumbered) app.settings.line_numbers = false;
    app.tree_width = TREE_WIDTH;
    app.panel_height = PANEL_HEIGHT;
    if (app.settings_domain) {
        app.tree_width = settings_load_length(app.settings_domain, "tree_width", TREE_WIDTH);
        app.panel_height = settings_load_length(app.settings_domain, "panel_height", PANEL_HEIGHT);
    }
    app.files = explorer_create();
    app.watch = watcher_create();
    app.list_painter = rows_create(12);
    app.suggest = completion_create();
    app.find = search_create();
    if (!app.watch || !app.files || !app.list_painter || !app.suggest || !app.find) fail("views");
    app.tab = new_tab(&app);
    if (!app.tab || (text && !editor_load(app.tab->ed, text, strlen(text)))) fail("editor");
    free(text);
    restyle(&app, app.settings.mode != MODE_LIGHT);
    if (snapshot_path) {
        char *loaded = NULL;
        size_t length;
        if (path && (file_load(&app.tab->file, path, &loaded, &length) != FILE_OK ||
                     !editor_load(app.tab->ed, loaded, length))) return EXIT_FAILURE;
        free(loaded);
        return snapshot(&app, snapshot_path);
    }
    app.open_at_start = path;

    if (app.bench_total) {
        app.edit_ms = calloc((size_t)app.bench_total, sizeof(double));
        app.preedit_ms = calloc((size_t)app.bench_total, sizeof(double));
        app.render_ms = calloc((size_t)app.bench_total * 2, sizeof(double));
        app.present_ms = calloc((size_t)app.bench_total * 2, sizeof(double));
        if (!app.edit_ms || !app.preedit_ms || !app.render_ms || !app.present_ms) return EXIT_FAILURE;
    }
    const libcocoa_application_callbacks callbacks = {
        .quit_title = "Reml IDE を終了", .quit_after_last_window = false,
        .start = start, .context = &app};
    libcocoa_application_run(&callbacks);
    return EXIT_SUCCESS;
}
