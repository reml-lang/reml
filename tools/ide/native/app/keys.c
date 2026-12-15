#include "app_state.h"
#include "app_services.h"
#include "emacs.h"
#include "input_source.h"
#include "vim.h"

/* Vim and Emacs key handling on the editor: the host that gives the state machine the
 * text and the selection, the keys it takes, and what shows its mode. */

enum {
    KEY_RETURN = 36, KEY_TAB = 48, KEY_DELETE = 51, KEY_ESCAPE = 53, KEY_KEYPAD_ENTER = 76, KEY_EISU = 102,
    KEY_SPACE = 49, KEY_HOME = 115, KEY_PAGE_UP = 116, KEY_END = 119, KEY_PAGE_DOWN = 121,
    KEY_KANA = 104, KEY_FORWARD_DELETE = 117, KEY_LEFT = 123, KEY_RIGHT = 124, KEY_DOWN = 125, KEY_UP = 126,
    JJ_WINDOW_MS = 500
};

static editor *current_editor(void *context) { return ((app_state *)context)->tab->ed; }
static const document *current_document(void *context) { return editor_document(current_editor(context)); }

/* The text as Vim sees it: a final line break does not start another line. */
static size_t host_line_count(void *context)
{
    const document *doc = current_document(context);
    size_t count = doc_line_count(doc);
    if (count > 1 && doc_line_start(doc, count - 1) == doc_length(doc)) --count;
    return count;
}

static size_t host_length(void *context) { return doc_length(current_document(context)); }
static size_t host_line_start(void *context, size_t line) { return doc_line_start(current_document(context), line); }
static size_t host_line_end(void *context, size_t line) { return doc_line_end(current_document(context), line); }

static size_t host_line_of(void *context, size_t offset)
{
    const size_t line = doc_line_of(current_document(context), offset), count = host_line_count(context);
    return line < count ? line : count - 1;
}

static void host_copy(void *context, size_t start, size_t end, char *out)
{
    doc_visible_copy(current_document(context), start, end, out);
}

static void host_replace(void *context, size_t start, size_t end, const char *text, size_t length)
{
    const editor_change change = {start, end, text, length};
    editor_apply(current_editor(context), &change, 1);
}

static void host_get_selection(void *context, size_t *anchor, size_t *cursor)
{
    const editor_view view = editor_get_view(current_editor(context));
    *anchor = view.anchor;
    *cursor = view.cursor;
}

static void host_select(void *context, size_t anchor, size_t cursor)
{
    editor_set_selection(current_editor(context), anchor, cursor);
}

static void host_undo_begin(void *context)
{
    app_state *app = context;
    editor_hold_undo(app->tab->ed, true);
    app->vim_held = app->tab->ed;
}

/* The editor may be gone, as when its tab was closed. */
static void host_undo_end(void *context)
{
    app_state *app = context;
    if (!app->vim_held) return;
    for (size_t i = 0; i < tabs_count(app->tabs); ++i) {
        if (tabs_at(app->tabs, i)->ed == app->vim_held) editor_hold_undo(app->vim_held, false);
    }
    app->vim_held = NULL;
}

static bool host_undo(void *context) { return editor_undo(current_editor(context)); }
static bool host_redo(void *context) { return editor_redo(current_editor(context)); }

static char *host_clipboard_get(void *context)
{
    (void)context;
    libcocoa_ref string = libcocoa_pasteboard_read_text(libcocoa_pasteboard_general());
    const char *text = string ? libcocoa_string_utf8(string) : NULL;
    return text ? strdup(text) : NULL;
}

static void host_clipboard_set(void *context, const char *text, size_t length)
{
    (void)context;
    char *copy = malloc(length + 1);
    if (!copy) return;
    memcpy(copy, text, length);
    copy[length] = '\0';
    copy_text(copy);
    free(copy);
}

/* Ex commands that need the application: files, tabs. */
static bool host_command(void *context, const char *line)
{
    app_state *app = context;
    while (*line == ' ' || *line == ':') ++line;
    char word[16] = "";
    size_t length = 0;
    while (line[length] && line[length] != ' ' && length + 1 < sizeof(word)) {
        word[length] = line[length];
        ++length;
    }
    word[length] = '\0';
    const char *argument = line + length;
    while (*argument == ' ') ++argument;
    if (!strcmp(word, "w") || !strcmp(word, "write")) {
        menu_save(app);
    } else if (!strcmp(word, "q") || !strcmp(word, "quit") || !strcmp(word, "bd") || !strcmp(word, "bdelete")) {
        menu_close_tab(app);
    } else if (!strcmp(word, "q!") || !strcmp(word, "quit!")) {
        editor_mark_saved(app->tab->ed);
        menu_close_tab(app);
    } else if (!strcmp(word, "wq") || !strcmp(word, "x") || !strcmp(word, "xit")) {
        menu_save(app);
        if (!editor_modified(app->tab->ed)) menu_close_tab(app);
    } else if (!strcmp(word, "e") || !strcmp(word, "edit")) {
        if (*argument) open_path(app, argument);
        else menu_reload(app);
    } else if (!strcmp(word, "bn") || !strcmp(word, "bnext") || !strcmp(word, "tabn")) {
        menu_next_tab(app);
    } else if (!strcmp(word, "bp") || !strcmp(word, "bprevious") || !strcmp(word, "tabp")) {
        menu_previous_tab(app);
    } else if (!strcmp(word, "enew") || !strcmp(word, "new")) {
        menu_new(app);
    } else {
        return false;
    }
    return true;
}

/* The same text for Emacs, which sees the final empty line after a line break. */
static size_t emacs_line_count(void *context) { return doc_line_count(current_document(context)); }
static size_t emacs_line_of(void *context, size_t offset) { return doc_line_of(current_document(context), offset); }
static size_t emacs_page_lines(void *context) { return editor_page_lines(current_editor(context)); }

/* What Emacs asks of the application. */
static bool emacs_host_command(void *context, emacs_command which)
{
    app_state *app = context;
    switch (which) {
    case EMACS_CMD_SAVE: menu_save(app); break;
    case EMACS_CMD_SAVE_AS: menu_save_as(app); break;
    case EMACS_CMD_OPEN_FILE: menu_open_file(app); break;
    case EMACS_CMD_CLOSE_TAB: menu_close_tab(app); break;
    case EMACS_CMD_FIND_FORWARD:
        if (findbar_shown(app->bar)) find_step(app, false);
        else menu_find(app);
        break;
    case EMACS_CMD_FIND_BACKWARD:
        if (findbar_shown(app->bar)) find_step(app, true);
        else menu_find(app);
        break;
    case EMACS_CMD_REPLACE: menu_replace(app); break;
    case EMACS_CMD_GO_TO_LINE: menu_go_to_line(app); break;
    case EMACS_CMD_COMMENT: menu_comment(app); break;
    case EMACS_CMD_NEXT_TAB: menu_next_tab(app); break;
    case EMACS_CMD_PREVIOUS_TAB: menu_previous_tab(app); break;
    case EMACS_CMD_CANCEL: editor_command(app->tab->ed, WH_COMMAND_CANCEL, false); break;
    }
    return true;
}

bool keys_enabled(const app_state *app)
{
    return (app->settings.keymap == KEYMAP_VIM && app->vim) || (app->settings.keymap == KEYMAP_EMACS && app->emacs);
}

/* What the editor and the input source look like in the current mode. */
static void show_mode(app_state *app)
{
    if (!keys_enabled(app)) return;
    if (app->settings.keymap == KEYMAP_EMACS) {
        editor_set_caret_shape(app->tab->ed, EDITOR_CARET_BAR);
        return;
    }
    const vim_mode mode = vim_mode_of(app->vim);
    editor_set_caret_shape(app->tab->ed, mode == VIM_INSERT ? EDITOR_CARET_BAR : EDITOR_CARET_BLOCK);
    if (!app->settings.vim_ime || !app->focused) return;
    if (mode == VIM_INSERT) input_source_restore();
    else input_source_use_ascii();
}

static void sync_options(app_state *app)
{
    vim_options *options = vim_options_of(app->vim);
    options->clipboard = app->settings.vim_clipboard;
    options->autoindent = true;
    options->shiftwidth = options->tabstop = app->settings.indent_width;
    options->expandtab = true;
    options->ignorecase = true;
    options->smartcase = true;
}

void keys_prepare_editor(app_state *app, editor *ed)
{
    editor_set_caret_shape(ed, keys_enabled(app) && app->settings.keymap == KEYMAP_VIM && vim_mode_of(app->vim) != VIM_INSERT
                                   ? EDITOR_CARET_BLOCK : EDITOR_CARET_BAR);
}

void keys_settings_changed(app_state *app)
{
    if (app->settings.keymap == KEYMAP_VIM && !app->vim) {
        const vim_host host = {
            .context = app, .length = host_length, .line_count = host_line_count, .line_start = host_line_start,
            .line_end = host_line_end, .line_of = host_line_of, .copy = host_copy, .replace = host_replace,
            .get_selection = host_get_selection, .select = host_select, .undo_begin = host_undo_begin,
            .undo_end = host_undo_end, .undo = host_undo, .redo = host_redo, .clipboard_get = host_clipboard_get,
            .clipboard_set = host_clipboard_set, .command = host_command};
        app->vim = vim_create(&host);
    }
    if (app->vim) {
        if (app->settings.keymap == KEYMAP_VIM) {
            sync_options(app);
        } else {
            vim_reset(app->vim);
            input_source_restore();
        }
    }
    if (app->settings.keymap == KEYMAP_EMACS && !app->emacs) {
        const emacs_host host = {
            .context = app, .length = host_length, .line_count = emacs_line_count, .line_start = host_line_start,
            .line_end = host_line_end, .line_of = emacs_line_of, .copy = host_copy, .replace = host_replace,
            .get_selection = host_get_selection, .select = host_select, .undo = host_undo, .redo = host_redo,
            .page_lines = emacs_page_lines, .clipboard_get = host_clipboard_get, .clipboard_set = host_clipboard_set,
            .command = emacs_host_command};
        app->emacs = emacs_create(&host);
    }
    if (app->emacs) {
        if (app->settings.keymap == KEYMAP_EMACS) {
            emacs_options *options = emacs_options_of(app->emacs);
            options->clipboard = app->settings.emacs_clipboard;
            options->escape_is_meta = app->settings.emacs_escape_meta;
            options->tab_width = (unsigned)app->settings.indent_width;
        } else {
            emacs_reset(app->emacs);
        }
    }
    /* Vim and Emacs take their keys before the input method does. */
    if (app->input) wh_input_set_key_priority(app->input, app->settings.keymap != KEYMAP_STANDARD);
    for (size_t i = 0; i < tabs_count(app->tabs); ++i) keys_prepare_editor(app, tabs_at(app->tabs, i)->ed);
    show_mode(app);
    if (app->settings.keymap != KEYMAP_VIM || !app->settings.vim_ime) input_source_restore();
    if (app->surface) relayout(app); /* The status line comes and goes with Vim. */
}

void keys_document_changed(app_state *app)
{
    if (app->emacs) emacs_reset(app->emacs);
    if (!app->vim) {
        if (app->emacs) {
            for (size_t i = 0; i < tabs_count(app->tabs); ++i) keys_prepare_editor(app, tabs_at(app->tabs, i)->ed);
            show_mode(app);
        }
        return;
    }
    host_undo_end(app);
    vim_reset(app->vim);
    for (size_t i = 0; i < tabs_count(app->tabs); ++i) keys_prepare_editor(app, tabs_at(app->tabs, i)->ed);
    show_mode(app);
}

void keys_focus(app_state *app, bool focused)
{
    if (!keys_enabled(app)) return;
    if (focused) show_mode(app);
    else input_source_restore();
}

/* The key as Vim names it, or false for a key that is not its business. */
static bool translate(const wh_key *key, uint32_t *out)
{
    switch (key->native_code) {
    case KEY_ESCAPE: *out = VIM_KEY_ESCAPE; return true;
    case KEY_RETURN: case KEY_KEYPAD_ENTER: *out = VIM_KEY_RETURN; return true;
    case KEY_DELETE: *out = VIM_KEY_BACKSPACE; return true;
    case KEY_TAB: *out = VIM_KEY_TAB; return true;
    case KEY_LEFT: *out = VIM_KEY_LEFT; return true;
    case KEY_RIGHT: *out = VIM_KEY_RIGHT; return true;
    case KEY_UP: *out = VIM_KEY_UP; return true;
    case KEY_DOWN: *out = VIM_KEY_DOWN; return true;
    case KEY_FORWARD_DELETE: *out = 'x'; return true;
    default: break;
    }
    const unsigned char *text = (const unsigned char *)key->characters;
    if (!text || !*text) return false;
    uint32_t code = text[0];
    if (code >= 0xf0) code = (code & 0x07u) << 18 | (text[1] & 0x3fu) << 12 | (text[2] & 0x3fu) << 6 | (text[3] & 0x3fu);
    else if (code >= 0xe0) code = (code & 0x0fu) << 12 | (text[1] & 0x3fu) << 6 | (text[2] & 0x3fu);
    else if (code >= 0xc0) code = (code & 0x1fu) << 6 | (text[1] & 0x3fu);
    if (code >= 0xf700 && code <= 0xf8ff) return false; /* Function and navigation keys. */
    if ((key->modifiers & WH_MOD_CONTROL) && code >= 'a' && code <= 'z') code &= 0x1f;
    *out = code;
    return true;
}

/* The key as Emacs names it. False for one that is left to the editor and the input method. */
static bool translate_emacs(const app_state *app, const wh_key *key, emacs_event *out)
{
    unsigned mods = 0;
    if (key->modifiers & WH_MOD_CONTROL) mods |= EMACS_CTRL;
    if (key->modifiers & WH_MOD_ALT) {
        if (!app->settings.emacs_option_meta) return false;
        mods |= EMACS_META;
    }
    uint32_t code;
    switch (key->native_code) {
    case KEY_ESCAPE: code = EMACS_KEY_ESCAPE; break;
    case KEY_RETURN: case KEY_KEYPAD_ENTER: code = EMACS_KEY_RETURN; break;
    case KEY_DELETE: code = EMACS_KEY_BACKSPACE; break;
    case KEY_FORWARD_DELETE: code = EMACS_KEY_DELETE; break;
    case KEY_TAB: code = EMACS_KEY_TAB; break;
    case KEY_LEFT: code = EMACS_KEY_LEFT; break;
    case KEY_RIGHT: code = EMACS_KEY_RIGHT; break;
    case KEY_UP: code = EMACS_KEY_UP; break;
    case KEY_DOWN: code = EMACS_KEY_DOWN; break;
    case KEY_HOME: code = EMACS_KEY_HOME; break;
    case KEY_END: code = EMACS_KEY_END; break;
    case KEY_PAGE_UP: code = EMACS_KEY_PAGE_UP; break;
    case KEY_PAGE_DOWN: code = EMACS_KEY_PAGE_DOWN; break;
    case KEY_SPACE: code = ' '; break;
    default: {
        uint32_t plain;
        if (!translate(key, &plain)) return false;
        /* translate() turned Control-letters into control codes; undo that. */
        if ((key->modifiers & WH_MOD_CONTROL) && plain >= 1 && plain <= 26) plain += 'a' - 1;
        code = plain;
        break;
    }
    }
    if (mods && code >= 'A' && code <= 'Z') code += 'a' - 'A';
    out->code = code;
    out->mods = mods;
    return true;
}

static bool handle_emacs(app_state *app, const wh_key *key)
{
    emacs_event event;
    if (!translate_emacs(app, key, &event)) return false;
    if (event.code == EMACS_KEY_ESCAPE && !event.mods && completion_open(app->suggest)) return false;
    const bool used = emacs_key(app->emacs, event);
    if (used) {
        ime_context_notify_text_changed(app->ime);
        frame(app);
    }
    return used;
}

bool keys_handle(app_state *app, const wh_key *key)
{
    if (!keys_enabled(app) || app->tree_focus || app->panel_active || palette_shown(app->box)) return false;
    if ((key->modifiers & WH_MOD_SUPER) || editor_document(app->tab->ed)->composing) return false;
    if (app->settings.keymap == KEYMAP_EMACS) return handle_emacs(app, key);
    const vim_mode before = vim_mode_of(app->vim);
    /* The key that switches to the Japanese input source would leave Normal mode composing. */
    if (key->native_code == KEY_KANA && before != VIM_INSERT && app->settings.vim_ime) return true;
    uint32_t code;
    if (!translate(key, &code)) return false;
    if (before == VIM_INSERT) {
        if (completion_open(app->suggest)) return false;
        const int escape = app->settings.vim_escape;
        const uint64_t now = (uint64_t)now_ms();
        const uint32_t wanted = escape == VIM_ESCAPE_JJ ? 'j' : 'k';
        if (escape != VIM_ESCAPE_NONE && code == wanted && app->vim_previous == 'j' &&
            now - app->vim_previous_at < JJ_WINDOW_MS) {
            /* The first j was typed already, so it goes. */
            const editor_view view = editor_get_view(app->tab->ed);
            if (view.cursor > 0 && view.anchor == view.cursor) {
                const editor_change change = {view.cursor - 1, view.cursor, "", 0};
                editor_apply(app->tab->ed, &change, 1);
                code = VIM_KEY_ESCAPE;
            }
        }
        app->vim_previous = code;
        app->vim_previous_at = now;
    }
    const bool used = vim_key(app->vim, code);
    show_mode(app);
    ime_context_notify_text_changed(app->ime);
    frame(app);
    return used || before != VIM_INSERT;
}

size_t keys_status(app_state *app, char *out, size_t capacity)
{
    if (!keys_enabled(app)) {
        if (capacity) out[0] = '\0';
        return 0;
    }
    if (app->settings.keymap == KEYMAP_EMACS) return emacs_status(app->emacs, out, capacity);
    return vim_status(app->vim, out, capacity);
}
