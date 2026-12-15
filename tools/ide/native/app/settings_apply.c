#include "app_state.h"
#include "app_services.h"

#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>

/* Applying the settings, the appearance and the colouring, and keeping the open files in step with the disk. */

static void set_highlight(app_state *app, bool on)
{
    for (size_t i = 0; i < tabs_count(app->tabs); ++i) {
        tab *one = tabs_at(app->tabs, i);
        if (on && !one->colors) {
            one->colors = highlight_create(one->ed);
            if (!one->colors) return; /* Built without the lexer. */
            highlight_set_colors(one->colors, app->theme->tokens);
            editor_set_highlighter(one->ed, highlight_line, one->colors);
            editor_set_quoted(one->ed, highlight_quoted, one->colors);
        } else if (!on) {
            editor_set_highlighter(one->ed, NULL, NULL);
            editor_set_quoted(one->ed, NULL, NULL);
            highlight_destroy(one->colors);
            one->colors = NULL;
        }
    }
}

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

void style_editor(app_state *app, editor *ed)
{
    const editor_style style = current_style(app);
    editor_set_style(ed, &style);
}

/* Gives everything the fonts and colours of the settings, in the dark or light
 * form of the theme. */
void restyle(app_state *app, bool dark)
{
    app->theme = theme_get(app->settings.theme, dark);
    for (size_t i = 0; i < tabs_count(app->tabs); ++i) {
        tab *one = tabs_at(app->tabs, i);
        style_editor(app, one->ed);
        highlight_set_colors(one->colors, app->theme->tokens);
        problems_set_colors(one->found, app->theme->error, app->theme->warning);
    }
    /* Output stays in the fixed pitch font so that its columns line up. */
    editor_style style = current_style(app);
    style.font.family = app->settings.mono_font;
    style.font.proportional = false;
    style.background = app->theme->panel;
    editor_set_style(app->panel, &style);
    if (app->list_painter) rows_set_note_color(app->list_painter, app->theme->dim);
    if (app->surface) relayout(app);
}

void appearance_changed(void *context, bool dark) { restyle(context, dark); }

void apply_appearance(app_state *app)
{
    static const libcocoa_window_appearance appearances[] = {
        LIBCOCOA_APPEARANCE_SYSTEM, LIBCOCOA_APPEARANCE_LIGHT, LIBCOCOA_APPEARANCE_DARK};
    libcocoa_application_set_appearance(appearances[app->settings.mode]);
    restyle(app, libcocoa_application_is_dark());
}

static bool looks_differ(const ide_settings *a, const ide_settings *b)
{
    return a->mode != b->mode || a->theme != b->theme || a->proportional != b->proportional ||
           a->ligatures != b->ligatures || a->font_size != b->font_size ||
           a->line_percent != b->line_percent || strcmp(a->mono_font, b->mono_font) ||
           strcmp(a->standard_font, b->standard_font);
}

static bool is_file(const char *path)
{
    struct stat info;
    return path && *path && !stat(path, &info) && S_ISREG(info.st_mode);
}

const char *tool_reml(const app_state *app)
{
    const char *path = getenv("REML_CLI");
    if (path && *path) return path;
    return is_file(app->settings.reml_path) ? app->settings.reml_path : IDE_REML_CLI;
}

static const char *server_of(const ide_settings *settings)
{
    const char *path = getenv("REML_LSP");
    if (path && *path) return path;
    return is_file(settings->frontend_path) ? settings->frontend_path : IDE_REML_LSP;
}

const char *tool_server(const app_state *app)
{
    return server_of(&app->settings);
}

/* reml finds the frontend by these two variables; they are set for what the IDE starts. */
void apply_tools(const app_state *app)
{
    static const char *const names[] = {"REML_FRONTEND", "REML_CLI_FRONTEND"};
    static bool captured, preset[2];
    if (!captured) {
        for (int i = 0; i < 2; ++i) preset[i] = getenv(names[i]) && *getenv(names[i]);
        captured = true;
    }
    const bool own = is_file(app->settings.frontend_path);
    for (int i = 0; i < 2; ++i) {
        if (preset[i]) continue;
        if (own) setenv(names[i], app->settings.frontend_path, 1);
        else unsetenv(names[i]);
    }
}

void apply_key_repeat(app_state *app)
{
    const ide_settings *settings = &app->settings;
    if (!app->input) return;
    wh_input_set_key_repeat(app->input, settings->own_repeat ? settings->repeat_delay / 1000.0 : 0,
                            settings->own_repeat ? settings->repeat_interval / 1000.0 : 0);
}

static void apply_settings(void *context, ide_settings settings)
{
    app_state *app = context;
    const ide_settings before = app->settings;
    app->settings = settings;
    if (strcmp(settings.reml_path, before.reml_path) || strcmp(settings.frontend_path, before.frontend_path)) {
        apply_tools(app);
        /* The server is the frontend, so a new one starts if the old is gone. */
        if (settings.analysis && strcmp(server_of(&settings), server_of(&before))) {
            stop_analysis(app);
            start_analysis(app);
        }
    }
    if (settings.highlight != before.highlight) set_highlight(app, settings.highlight);
    if (settings.analysis != before.analysis) {
        if (settings.analysis) start_analysis(app);
        else stop_analysis(app);
        relayout(app); /* The status line comes or goes. */
    }
    if (looks_differ(&before, &settings)) apply_appearance(app);
    if (settings.line_numbers != before.line_numbers) {
        for (size_t i = 0; i < tabs_count(app->tabs); ++i) {
            editor_set_line_numbers(tabs_at(app->tabs, i)->ed, settings.line_numbers);
        }
        if (app->ime) ime_context_notify_layout_changed(app->ime);
    }
    if (settings.auto_indent != before.auto_indent) {
        for (size_t i = 0; i < tabs_count(app->tabs); ++i) {
            editor_set_auto_indent(tabs_at(app->tabs, i)->ed, settings.auto_indent);
        }
    }
    if (settings.keymap != before.keymap || settings.vim_ime != before.vim_ime ||
        settings.vim_clipboard != before.vim_clipboard || settings.indent_width != before.indent_width ||
        settings.emacs_clipboard != before.emacs_clipboard || settings.emacs_escape_meta != before.emacs_escape_meta) {
        keys_settings_changed(app);
    }
    if (settings.indent_width != before.indent_width) {
        for (size_t i = 0; i < tabs_count(app->tabs); ++i) {
            editor_set_indent(tabs_at(app->tabs, i)->ed, settings.indent_width);
        }
    }
    if (settings.own_repeat != before.own_repeat || settings.repeat_delay != before.repeat_delay ||
        settings.repeat_interval != before.repeat_interval) apply_key_repeat(app);
    if (app->settings_domain && !settings_save(app->settings_domain, &settings)) {
        fprintf(stderr, "reml-ide: cannot save the settings\n");
    }
    frame(app);
}

void menu_settings(void *context)
{
    app_state *app = context;
    if (!app->preferences) {
        app->preferences = settings_window_create(app->settings, apply_settings, app);
    }
    settings_window_show(app->preferences);
}

void menu_toggle_line_numbers(void *context)
{
    app_state *app = context;
    ide_settings settings = app->settings;
    settings.line_numbers = !settings.line_numbers;
    settings_window_set_line_numbers(app->preferences, settings.line_numbers);
    apply_settings(app, settings);
}

/* Bigger or smaller text, or the default, as the settings have it. */
static void change_font_size(app_state *app, int direction)
{
    ide_settings settings = app->settings;
    settings.font_size = settings_font_step(settings.font_size, direction);
    if (settings.font_size == app->settings.font_size) return;
    settings_window_set_font_size(app->preferences, settings.font_size);
    apply_settings(app, settings);
}

void menu_zoom_in(void *context) { change_font_size(context, 1); }

void menu_zoom_out(void *context) { change_font_size(context, -1); }

void menu_zoom_reset(void *context) { change_font_size(context, 0); }

static void sync_file(app_state *app, bool discard)
{
    const disk_state state = disk_sync(&app->tab->disk, app->tab->ed, &app->tab->file, discard);
    if (state == DISK_SAME) {
        if (app->tab->notice != DISK_RELOADED) app->tab->notice = DISK_SAME;
        frame(app);
        return;
    }
    app->tab->notice = state;
    if (state != DISK_RELOADED) {
        frame(app);
        return;
    }
    dismiss(app);
    app->tab->notice_version = editor_document(app->tab->ed)->text_version;
    ime_context_notify_text_changed(app->ime);
    frame(app);
    check_saved(app); /* After the frame, which forgets results for old text. */
}

static void apply_disk_changes(void *context)
{
    app_state *app = context;
    libcocoa_watch_cancel(app->watch_timer);
    app->watch_timer = NULL;
    /* Whatever postponed these repaints afterwards and schedules them again. */
    if (app->asking || app->dialog) return;
    if (app->folders_changed) {
        app->folders_changed = false;
        refresh_tree(app);
    }
    if (app->file_changed && !editor_document(app->tab->ed)->composing) {
        app->file_changed = false;
        sync_file(app, false);
    }
}

void schedule_disk(app_state *app)
{
    if (app->watch_timer || app->asking || app->dialog) return;
    if (!app->folders_changed && !(app->file_changed && !editor_document(app->tab->ed)->composing)) return;
    app->watch_timer = libcocoa_watch_after(DISK_DELAY, apply_disk_changes, app);
}

void disk_events(void *context)
{
    app_state *app = context;
    watcher_read(app->watch, &app->file_changed, &app->folders_changed);
    schedule_disk(app);
}

void menu_reload(void *context)
{
    app_state *app = context;
    if (app->dialog) return;
    end_composition(app);
    sync_file(app, true);
}

bool can_reload(void *context)
{
    const app_state *app = context;
    struct stat info;
    return app->tab->file.path && !stat(app->tab->file.path, &info);
}
