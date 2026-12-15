#include <libcocoa/input_view.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <windowhost/macos_input.h>

struct wh_input {
    libcocoa_ref view;
    wh_input_callbacks callbacks;
    wh_key_release release;
    void *userdata;
};

static unsigned modifiers_from_native(unsigned native)
{
    unsigned result = 0;
    if (native & LIBCOCOA_MODIFIER_SHIFT) result |= WH_MOD_SHIFT;
    if (native & LIBCOCOA_MODIFIER_CONTROL) result |= WH_MOD_CONTROL;
    if (native & LIBCOCOA_MODIFIER_OPTION) result |= WH_MOD_ALT;
    if (native & LIBCOCOA_MODIFIER_COMMAND) result |= WH_MOD_SUPER;
    return result;
}

/* Selector names from AppKit's standard key bindings. Selecting variants add
 * "AndModifySelection" before the colon. */
static const struct { const char *name; wh_command command; } bindings[] = {
    {"moveLeft", WH_COMMAND_MOVE_LEFT}, {"moveBackward", WH_COMMAND_MOVE_LEFT},
    {"moveRight", WH_COMMAND_MOVE_RIGHT}, {"moveForward", WH_COMMAND_MOVE_RIGHT},
    {"moveUp", WH_COMMAND_MOVE_UP}, {"moveDown", WH_COMMAND_MOVE_DOWN},
    {"moveWordLeft", WH_COMMAND_MOVE_WORD_LEFT}, {"moveWordBackward", WH_COMMAND_MOVE_WORD_LEFT},
    {"moveWordRight", WH_COMMAND_MOVE_WORD_RIGHT}, {"moveWordForward", WH_COMMAND_MOVE_WORD_RIGHT},
    {"moveToBeginningOfLine", WH_COMMAND_MOVE_LINE_START}, {"moveToLeftEndOfLine", WH_COMMAND_MOVE_LINE_START},
    {"moveToBeginningOfParagraph", WH_COMMAND_MOVE_LINE_START},
    {"moveToEndOfLine", WH_COMMAND_MOVE_LINE_END}, {"moveToRightEndOfLine", WH_COMMAND_MOVE_LINE_END},
    {"moveToEndOfParagraph", WH_COMMAND_MOVE_LINE_END},
    {"moveToBeginningOfDocument", WH_COMMAND_MOVE_DOCUMENT_START},
    {"moveToEndOfDocument", WH_COMMAND_MOVE_DOCUMENT_END},
    {"pageUp", WH_COMMAND_PAGE_UP}, {"scrollPageUp", WH_COMMAND_PAGE_UP},
    {"pageDown", WH_COMMAND_PAGE_DOWN}, {"scrollPageDown", WH_COMMAND_PAGE_DOWN},
    {"scrollToBeginningOfDocument", WH_COMMAND_MOVE_DOCUMENT_START},
    {"scrollToEndOfDocument", WH_COMMAND_MOVE_DOCUMENT_END},
    {"selectAll", WH_COMMAND_SELECT_ALL}, {"cancelOperation", WH_COMMAND_CANCEL},
    {"insertNewline", WH_COMMAND_NEWLINE}, {"insertTab", WH_COMMAND_TAB},
    {"insertBacktab", WH_COMMAND_BACKTAB},
    {"deleteBackward", WH_COMMAND_DELETE_BACKWARD}, {"deleteForward", WH_COMMAND_DELETE_FORWARD},
    {"deleteWordBackward", WH_COMMAND_DELETE_WORD_BACKWARD},
    {"deleteWordForward", WH_COMMAND_DELETE_WORD_FORWARD},
    {"deleteToBeginningOfLine", WH_COMMAND_DELETE_TO_LINE_START},
    {"deleteToEndOfLine", WH_COMMAND_DELETE_TO_LINE_END},
    {"deleteToEndOfParagraph", WH_COMMAND_DELETE_TO_LINE_END},
    {"cut", WH_COMMAND_CUT}, {"copy", WH_COMMAND_COPY}, {"paste", WH_COMMAND_PASTE},
    {"undo", WH_COMMAND_UNDO}, {"redo", WH_COMMAND_REDO}
};

static wh_command command_from_selector(const char *selector, bool *extend)
{
    static const char suffix[] = "AndModifySelection";
    size_t length = strlen(selector);
    *extend = false;
    if (!length || selector[length - 1] != ':') return WH_COMMAND_NONE;
    --length;
    if (length > sizeof(suffix) - 1 &&
        !memcmp(selector + length - (sizeof(suffix) - 1), suffix, sizeof(suffix) - 1)) {
        length -= sizeof(suffix) - 1;
        *extend = true;
    }
    for (size_t i = 0; i < sizeof(bindings) / sizeof(bindings[0]); ++i) {
        if (strlen(bindings[i].name) == length && !memcmp(bindings[i].name, selector, length)) {
            return bindings[i].command;
        }
    }
    return WH_COMMAND_NONE;
}

static bool on_key(void *context, const libcocoa_input_key *native)
{
    wh_input *input = context;
    const wh_key key = {native->key_code, modifiers_from_native(native->modifiers), native->characters, native->repeat};
    return input->callbacks.key && input->callbacks.key(input->userdata, &key);
}

static void on_release(void *context, const libcocoa_input_key *native)
{
    wh_input *input = context;
    const wh_key key = {native->key_code, modifiers_from_native(native->modifiers), native->characters, false};
    if (input->release) input->release(input->userdata, &key);
}

wh_result wh_input_set_key_release(wh_input *input, wh_key_release release)
{
    if (!input) return WH_INVALID_ARGUMENT;
    if (!libcocoa_input_view_set_key_release(input->view, release ? on_release : NULL)) return WH_PLATFORM_ERROR;
    input->release = release;
    return WH_OK;
}

static bool on_command(void *context, const char *selector)
{
    wh_input *input = context;
    bool extend;
    const wh_command command = command_from_selector(selector, &extend);
    return command != WH_COMMAND_NONE && input->callbacks.command &&
           input->callbacks.command(input->userdata, command, extend);
}

static void on_pointer(void *context, const libcocoa_input_pointer *native)
{
    wh_input *input = context;
    const wh_pointer_kind kind = native->kind == LIBCOCOA_INPUT_POINTER_DOWN ? WH_POINTER_DOWN :
        native->kind == LIBCOCOA_INPUT_POINTER_DRAG ? WH_POINTER_DRAG : WH_POINTER_UP;
    const wh_pointer pointer = {kind, native->x, native->y, modifiers_from_native(native->modifiers),
                                native->click_count,
        native->button == LIBCOCOA_INPUT_BUTTON_MIDDLE ? WH_BUTTON_MIDDLE :
        native->button == LIBCOCOA_INPUT_BUTTON_SECONDARY ? WH_BUTTON_SECONDARY : WH_BUTTON_PRIMARY};
    if (input->callbacks.pointer) input->callbacks.pointer(input->userdata, &pointer);
}

static void on_scroll(void *context, const libcocoa_input_scroll *native)
{
    wh_input *input = context;
    const wh_scroll scroll = {native->x, native->y, native->delta_x, native->delta_y, native->precise,
                              modifiers_from_native(native->modifiers)};
    if (input->callbacks.scroll) input->callbacks.scroll(input->userdata, &scroll);
}

static void on_focus(void *context, bool focused)
{
    wh_input *input = context;
    if (input->callbacks.focus) input->callbacks.focus(input->userdata, focused);
}

wh_result wh_input_create(wh_window *window, const wh_input_callbacks *callbacks, void *userdata, wh_input **out)
{
    if (!out) return WH_INVALID_ARGUMENT;
    *out = NULL;
    if (!window || !callbacks) return WH_INVALID_ARGUMENT;
    wh_macos_view_ref content = wh_macos_content_view(window);
    if (!content) return WH_INVALID_STATE;
    wh_input *input = calloc(1, sizeof(*input));
    if (!input) return WH_OUT_OF_MEMORY;
    input->callbacks = *callbacks;
    input->userdata = userdata;
    static const libcocoa_input_view_callbacks native = {on_key, on_command, on_pointer, on_scroll, on_focus};
    input->view = libcocoa_input_view_create(&native, input);
    if (!input->view || !libcocoa_input_view_attach(input->view, content)) {
        wh_input_destroy(input);
        return WH_PLATFORM_ERROR;
    }
    *out = input;
    return WH_OK;
}

wh_result wh_input_take_focus(wh_input *input)
{
    if (!input) return WH_INVALID_ARGUMENT;
    return libcocoa_input_view_take_focus(input->view) ? WH_OK : WH_PLATFORM_ERROR;
}

wh_result wh_input_set_key_priority(wh_input *input, bool first)
{
    if (!input) return WH_INVALID_ARGUMENT;
    return libcocoa_input_view_set_key_priority(input->view, first) ? WH_OK : WH_PLATFORM_ERROR;
}

wh_result wh_input_set_key_repeat(wh_input *input, double delay, double interval)
{
    if (!input) return WH_INVALID_ARGUMENT;
    return libcocoa_input_view_set_key_repeat(input->view, delay, interval) ? WH_OK : WH_INVALID_ARGUMENT;
}

wh_result wh_input_set_cursor_areas(wh_input *input, const wh_cursor_area *areas, size_t count)
{
    static const libcocoa_cursor cursors[] = {
        LIBCOCOA_CURSOR_ARROW, LIBCOCOA_CURSOR_TEXT, LIBCOCOA_CURSOR_POINTING_HAND,
        LIBCOCOA_CURSOR_RESIZE_LEFT_RIGHT, LIBCOCOA_CURSOR_RESIZE_UP_DOWN};
    if (!input || (count && !areas) || count > SIZE_MAX / sizeof(libcocoa_cursor_area)) return WH_INVALID_ARGUMENT;
    libcocoa_cursor_area *native = count ? malloc(count * sizeof(*native)) : NULL;
    if (count && !native) return WH_OUT_OF_MEMORY;
    for (size_t i = 0; i < count; ++i) {
        if ((unsigned)areas[i].cursor > WH_CURSOR_RESIZE_UP_DOWN) {
            free(native);
            return WH_INVALID_ARGUMENT;
        }
        native[i] = (libcocoa_cursor_area){areas[i].x, areas[i].y, areas[i].width, areas[i].height,
                                           cursors[areas[i].cursor]};
    }
    const bool set = libcocoa_input_view_set_cursor_areas(input->view, native, count);
    free(native);
    return set ? WH_OK : WH_INVALID_ARGUMENT;
}

void wh_input_destroy(wh_input *input)
{
    if (!input) return;
    libcocoa_input_view_invalidate(input->view);
    libcocoa_release(input->view);
    free(input);
}

wh_macos_view_ref wh_macos_input_view(const wh_input *input)
{
    return input ? (wh_macos_view_ref)input->view : NULL;
}

void wh_macos_input_set_text_client(wh_input *input, void *text_client)
{
    if (input) libcocoa_input_view_set_text_input(input->view, text_client);
}
