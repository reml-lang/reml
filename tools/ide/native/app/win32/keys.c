/* Vim and Emacs keys on the editor: the host that gives the state machine the
 * text and the selection, and the keys it takes. Typed characters arrive as
 * WM_CHAR, which follows the keyboard layout; other keys and those with Control
 * or Alt are read from the key press. */
#include "app.h"

#include "input_source.h"

#include <stdlib.h>
#include <string.h>

enum { JJ_WINDOW_MS = 500 };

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
    return platform_clipboard_read();
}

static void host_clipboard_set(void *context, const char *text, size_t length)
{
    (void)context;
    char *copy = malloc(length + 1);
    if (!copy) return;
    memcpy(copy, text, length);
    copy[length] = '\0';
    platform_clipboard_write(copy);
    free(copy);
}

static void next_tab(app_state *app, bool back)
{
    app_key(app, WH_MOD_CONTROL | (back ? WH_MOD_SHIFT : 0), VK_TAB);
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
        save_current(app, false);
    } else if (!strcmp(word, "q") || !strcmp(word, "quit") || !strcmp(word, "bd") || !strcmp(word, "bdelete")) {
        close_tab(app, app->tab);
    } else if (!strcmp(word, "q!") || !strcmp(word, "quit!")) {
        editor_mark_saved(app->tab->ed);
        close_tab(app, app->tab);
    } else if (!strcmp(word, "wq") || !strcmp(word, "x") || !strcmp(word, "xit")) {
        save_current(app, false);
        if (!editor_modified(app->tab->ed)) close_tab(app, app->tab);
    } else if (!strcmp(word, "e") || !strcmp(word, "edit")) {
        if (*argument) open_path(app, argument);
        else reload_current(app);
    } else if (!strcmp(word, "bn") || !strcmp(word, "bnext") || !strcmp(word, "tabn")) {
        next_tab(app, false);
    } else if (!strcmp(word, "bp") || !strcmp(word, "bprevious") || !strcmp(word, "tabp")) {
        next_tab(app, true);
    } else if (!strcmp(word, "enew") || !strcmp(word, "new")) {
        app_key(app, WH_MOD_CONTROL, 'T');
    } else {
        return false;
    }
    return true;
}

/* The same text for Emacs, which sees the final empty line after a line break. */
static size_t emacs_lines(void *context) { return doc_line_count(current_document(context)); }
static size_t emacs_line_at(void *context, size_t offset) { return doc_line_of(current_document(context), offset); }
static size_t emacs_page_lines(void *context) { return editor_page_lines(current_editor(context)); }

/* What Emacs asks of the application. */
static bool emacs_host_command(void *context, emacs_command which)
{
    app_state *app = context;
    switch (which) {
    case EMACS_CMD_SAVE: save_current(app, false); break;
    case EMACS_CMD_SAVE_AS: save_current(app, true); break;
    case EMACS_CMD_OPEN_FILE: box_open_files(app); break;
    case EMACS_CMD_CLOSE_TAB: close_tab(app, app->tab); break;
    case EMACS_CMD_FIND_FORWARD:
        if (app->find_shown) find_step(app, false);
        else find_open(app, false);
        break;
    case EMACS_CMD_FIND_BACKWARD:
        if (app->find_shown) find_step(app, true);
        else find_open(app, false);
        break;
    case EMACS_CMD_REPLACE: find_open(app, true); break;
    case EMACS_CMD_GO_TO_LINE: box_open_line(app); break;
    case EMACS_CMD_COMMENT:
        if (is_reml(app)) editor_lines(app->tab->ed, EDITOR_COMMENT);
        break;
    case EMACS_CMD_NEXT_TAB: next_tab(app, false); break;
    case EMACS_CMD_PREVIOUS_TAB: next_tab(app, true); break;
    case EMACS_CMD_CANCEL: editor_command(app->tab->ed, WH_COMMAND_CANCEL, false); break;
    }
    return true;
}

static bool vim_on(const app_state *app) { return app->settings.keymap == KEYMAP_VIM && app->vim; }
static bool emacs_on(const app_state *app) { return app->settings.keymap == KEYMAP_EMACS && app->emacs; }

/* What the editor and the input method look like in the current mode. */
static void show_mode(app_state *app)
{
    if (emacs_on(app)) editor_set_caret_shape(app->tab->ed, EDITOR_CARET_BAR);
    if (!vim_on(app)) return;
    const vim_mode mode = vim_mode_of(app->vim);
    editor_set_caret_shape(app->tab->ed, mode == VIM_INSERT ? EDITOR_CARET_BAR : EDITOR_CARET_BLOCK);
    if (!app->settings.vim_ime || !app->focused || app->tree_focus || app->box.mode != BOX_NONE || app->find_focus)
        return;
    if (mode == VIM_INSERT) input_source_restore();
    else input_source_use_ascii();
}

void keys_prepare_editor(app_state *app, editor *ed)
{
    editor_set_caret_shape(ed, vim_on(app) && vim_mode_of(app->vim) != VIM_INSERT ? EDITOR_CARET_BLOCK
                                                                                 : EDITOR_CARET_BAR);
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
            vim_options *options = vim_options_of(app->vim);
            options->clipboard = app->settings.vim_clipboard;
            options->autoindent = true;
            options->shiftwidth = options->tabstop = app->settings.indent_width;
            options->expandtab = true;
            options->ignorecase = true;
            options->smartcase = true;
        } else {
            host_undo_end(app);
            vim_reset(app->vim);
            input_source_restore();
        }
    }
    if (app->settings.keymap == KEYMAP_EMACS && !app->emacs) {
        const emacs_host host = {
            .context = app, .length = host_length, .line_count = emacs_lines, .line_start = host_line_start,
            .line_end = host_line_end, .line_of = emacs_line_at, .copy = host_copy, .replace = host_replace,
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
    for (size_t i = 0; i < tabs_count(app->tabs); ++i) keys_prepare_editor(app, tabs_at(app->tabs, i)->ed);
    show_mode(app);
    if (app->settings.keymap != KEYMAP_VIM || !app->settings.vim_ime) input_source_restore();
}

void keys_document_changed(app_state *app)
{
    if (app->emacs) emacs_reset(app->emacs);
    if (app->vim) {
        host_undo_end(app);
        vim_reset(app->vim);
    }
    for (size_t i = 0; i < tabs_count(app->tabs); ++i) keys_prepare_editor(app, tabs_at(app->tabs, i)->ed);
    show_mode(app);
}

void keys_focus(app_state *app, bool focused)
{
    if (focused) show_mode(app);
    else if (vim_on(app)) input_source_restore();
}

/* Whether the keys are the document's. */
static bool editing(const app_state *app)
{
    return (vim_on(app) || emacs_on(app)) && !app->tree_focus && app->box.mode == BOX_NONE && !app->find_focus &&
           !busy(app) && !editor_document(app->tab->ed)->composing;
}

static void after(app_state *app)
{
    show_mode(app);
    if (app->ime) ime_context_notify_text_changed(app->ime);
    hold_caret(app);
    paint(app);
}

/* Gives Vim one key. False when it is left to the editor and the input method. */
static bool give_vim(app_state *app, uint32_t code)
{
    const vim_mode before = vim_mode_of(app->vim);
    if (before == VIM_INSERT) {
        if (completion_open(app->suggest)) return false;
        const int escape = app->settings.vim_escape;
        const ULONGLONG now = GetTickCount64();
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
    const bool used = vim_key(app->vim, code) || before != VIM_INSERT;
    if (used) after(app);
    else show_mode(app);
    return used;
}

static bool give_emacs(app_state *app, uint32_t code, unsigned mods)
{
    if (code == EMACS_KEY_ESCAPE && !mods && completion_open(app->suggest)) return false;
    const emacs_event event = {.code = code, .mods = mods};
    const bool used = emacs_key(app->emacs, event);
    if (used) after(app);
    return used;
}

bool keys_char(app_state *app, uint32_t code)
{
    if (code < 32 || code == 127 || !editing(app)) return false; /* Those come as key presses. */
    if (GetKeyState(VK_CONTROL) < 0 && GetKeyState(VK_MENU) >= 0) return false;
    return vim_on(app) ? give_vim(app, code) : give_emacs(app, code, 0);
}

/* The character a key types with Shift as it is, ignoring Control and Alt. */
static uint32_t key_character(unsigned vk)
{
    BYTE state[256] = {0};
    if (GetKeyState(VK_SHIFT) < 0) state[VK_SHIFT] = 0x80;
    WCHAR text[8];
    const int n = ToUnicodeEx(vk, MapVirtualKeyW(vk, MAPVK_VK_TO_VSC), state, text, 8, 4, GetKeyboardLayout(0));
    return n == 1 && text[0] >= 32 ? text[0] : 0;
}

bool keys_handle(app_state *app, const wh_key *key)
{
    if (!editing(app) || (key->modifiers & WH_MOD_SUPER)) return false;
    const bool ctrl = (key->modifiers & WH_MOD_CONTROL) != 0, alt = (key->modifiers & WH_MOD_ALT) != 0;
    const unsigned vk = key->native_code;
    uint32_t special = 0;
    switch (vk) {
    case VK_ESCAPE: special = 1; break;
    case VK_RETURN: special = 2; break;
    case VK_BACK: special = 3; break;
    case VK_DELETE: special = 4; break;
    case VK_TAB: special = 5; break;
    case VK_LEFT: special = 6; break;
    case VK_RIGHT: special = 7; break;
    case VK_UP: special = 8; break;
    case VK_DOWN: special = 9; break;
    case VK_HOME: special = 10; break;
    case VK_END: special = 11; break;
    case VK_PRIOR: special = 12; break;
    case VK_NEXT: special = 13; break;
    default: break;
    }
    if (vim_on(app)) {
        if (alt) return false;
        static const uint32_t names[] = {0, VIM_KEY_ESCAPE, VIM_KEY_RETURN, VIM_KEY_BACKSPACE, 'x', VIM_KEY_TAB,
                                         VIM_KEY_LEFT, VIM_KEY_RIGHT, VIM_KEY_UP, VIM_KEY_DOWN};
        if (special) {
            if (special >= sizeof(names) / sizeof(names[0]) || (ctrl && special == 5)) return false;
            return give_vim(app, names[special]);
        }
        /* Control-letters are control codes; the other keys come as WM_CHAR. */
        if (ctrl && vk >= 'A' && vk <= 'Z') return give_vim(app, (vk - 'A' + 1));
        if (ctrl && vk == VK_OEM_4) return give_vim(app, VIM_KEY_ESCAPE);
        return false;
    }
    if (ctrl && vk == VK_TAB) return false;
    unsigned mods = (ctrl ? EMACS_CTRL : 0) | (alt ? EMACS_META : 0);
    static const uint32_t names[] = {0, EMACS_KEY_ESCAPE, EMACS_KEY_RETURN, EMACS_KEY_BACKSPACE, EMACS_KEY_DELETE,
                                     EMACS_KEY_TAB, EMACS_KEY_LEFT, EMACS_KEY_RIGHT, EMACS_KEY_UP, EMACS_KEY_DOWN,
                                     EMACS_KEY_HOME, EMACS_KEY_END, EMACS_KEY_PAGE_UP, EMACS_KEY_PAGE_DOWN};
    if (special) return give_emacs(app, names[special], mods);
    if (!mods) return false; /* Typed characters come as WM_CHAR. */
    if (alt && !app->settings.emacs_option_meta) return false;
    uint32_t code = vk == VK_SPACE ? ' ' : vk >= 'A' && vk <= 'Z' ? 'a' + (vk - 'A') : key_character(vk);
    return code ? give_emacs(app, code, mods) : false;
}

size_t keys_status(app_state *app, char *out, size_t capacity)
{
    if (capacity) out[0] = '\0';
    if (vim_on(app)) return vim_status(app->vim, out, capacity);
    if (emacs_on(app)) return emacs_status(app->emacs, out, capacity);
    return 0;
}

void keys_destroy(app_state *app)
{
    if (vim_on(app)) input_source_restore();
    vim_destroy(app->vim);
    emacs_destroy(app->emacs);
    app->vim = NULL;
    app->emacs = NULL;
}
