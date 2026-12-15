#include <windowhost/macos_input.h>
#include <libcocoa/input_view.h>
#include <libcocoa/windows.h>
#include <objc/message.h>
#include <objc/runtime.h>
#include <stdio.h>
#include <stdlib.h>

#define CHECK(expression) do { \
    if (!(expression)) { \
        fprintf(stderr, "line %d: %s\n", __LINE__, #expression); \
        exit(EXIT_FAILURE); \
    } \
} while (0)

typedef struct {
    int releases;
    int commands;
    wh_command last;
    bool extend;
} record;

static void on_release(void *userdata, const wh_key *key)
{
    record *seen = userdata;
    CHECK(key->native_code == 12 && !key->repeat && key->characters[0] == 'q');
    ++seen->releases;
}

static bool on_command(void *userdata, wh_command command, bool extend)
{
    record *seen = userdata;
    ++seen->commands;
    seen->last = command;
    seen->extend = extend;
    return true;
}

static void perform(void *view, const char *selector)
{
    ((BOOL (*)(void *, SEL, SEL, id))objc_msgSend)(view, sel_registerName("tryToPerform:with:"),
                                                  sel_registerName(selector), nil);
}

int main(void)
{
    CHECK(libcocoa_application_initialize());
    wh_context *context;
    CHECK(wh_context_create(&context) == WH_OK);
    wh_window *window;
    const wh_window_options options = {.title = "input", .width = 200, .height = 120};
    CHECK(wh_window_create(context, &options, &window) == WH_OK);

    record seen = {0};
    const wh_input_callbacks callbacks = {.command = on_command};
    wh_input *input;
    CHECK(wh_input_create(window, &callbacks, &seen, &input) == WH_OK);
    void *view = wh_macos_input_view(input);
    CHECK(view);
    CHECK(wh_input_set_key_release(NULL, on_release) == WH_INVALID_ARGUMENT);
    CHECK(wh_input_set_key_release(input, on_release) == WH_OK);
    libcocoa_ref up = libcocoa_key_event(wh_macos_window(window), "q", 12, false, false);
    CHECK(up);
    ((void (*)(void *, SEL, void *))objc_msgSend)(view, sel_registerName("keyUp:"), up);
    CHECK(seen.releases == 1);
    CHECK(wh_input_set_key_release(input, NULL) == WH_OK);
    libcocoa_release(up);

    perform(view, "moveUp:");
    CHECK(seen.commands == 1 && seen.last == WH_COMMAND_MOVE_UP && !seen.extend);
    perform(view, "moveWordLeftAndModifySelection:");
    CHECK(seen.commands == 2 && seen.last == WH_COMMAND_MOVE_WORD_LEFT && seen.extend);
    perform(view, "deleteForward:");
    CHECK(seen.commands == 3 && seen.last == WH_COMMAND_DELETE_FORWARD && !seen.extend);
    perform(view, "complete:");
    CHECK(seen.commands == 3);
    /* Edit menu actions reach the view itself. */
    ((void (*)(void *, SEL, id))objc_msgSend)(view, sel_registerName("paste:"), nil);
    CHECK(seen.commands == 4 && seen.last == WH_COMMAND_PASTE);
    ((void (*)(void *, SEL, id))objc_msgSend)(view, sel_registerName("redo:"), nil);
    CHECK(seen.commands == 5 && seen.last == WH_COMMAND_REDO);

    /* The text pointer covers everything until areas are given. */
    CHECK(libcocoa_input_view_cursor_at(view, 10, 10) == LIBCOCOA_CURSOR_TEXT);
    const wh_cursor_area areas[] = {
        {0, 0, 50, 120, WH_CURSOR_ARROW},
        {50, 0, 150, 120, WH_CURSOR_TEXT},
        {47, 0, 7, 120, WH_CURSOR_RESIZE_LEFT_RIGHT}, /* Over both. */
        {80, 40, 40, 30, WH_CURSOR_POINTING_HAND},    /* Inside one. */
    };
    CHECK(wh_input_set_cursor_areas(input, areas, 4) == WH_OK);
    CHECK(libcocoa_input_view_cursor_at(view, 10, 10) == LIBCOCOA_CURSOR_ARROW);
    CHECK(libcocoa_input_view_cursor_at(view, 48, 10) == LIBCOCOA_CURSOR_RESIZE_LEFT_RIGHT);
    CHECK(libcocoa_input_view_cursor_at(view, 52, 10) == LIBCOCOA_CURSOR_RESIZE_LEFT_RIGHT);
    CHECK(libcocoa_input_view_cursor_at(view, 60, 10) == LIBCOCOA_CURSOR_TEXT);
    CHECK(libcocoa_input_view_cursor_at(view, 90, 50) == LIBCOCOA_CURSOR_POINTING_HAND);
    CHECK(libcocoa_input_view_cursor_at(view, 250, 10) == LIBCOCOA_CURSOR_ARROW);
    ((void (*)(void *, SEL))objc_msgSend)(view, sel_registerName("resetCursorRects"));
    const wh_cursor_area broken = {0, 0, -1, 10, WH_CURSOR_TEXT};
    CHECK(wh_input_set_cursor_areas(input, &broken, 1) == WH_INVALID_ARGUMENT);
    CHECK(wh_input_set_cursor_areas(input, NULL, 1) == WH_INVALID_ARGUMENT);
    CHECK(libcocoa_input_view_cursor_at(view, 90, 50) == LIBCOCOA_CURSOR_POINTING_HAND);
    CHECK(wh_input_set_cursor_areas(input, NULL, 0) == WH_OK);
    CHECK(libcocoa_input_view_cursor_at(view, 10, 10) == LIBCOCOA_CURSOR_TEXT);

    CHECK(wh_input_set_key_repeat(input, 0.3, 0.05) == WH_OK);
    CHECK(wh_input_set_key_repeat(input, 0.3, 0) == WH_INVALID_ARGUMENT);
    CHECK(wh_input_set_key_repeat(input, 0, 0) == WH_OK);
    CHECK(wh_input_set_key_repeat(NULL, 0, 0) == WH_INVALID_ARGUMENT);
    CHECK(wh_input_set_key_priority(input, true) == WH_OK);
    CHECK(wh_input_set_key_priority(input, false) == WH_OK);
    CHECK(wh_input_set_key_priority(NULL, true) == WH_INVALID_ARGUMENT);

    wh_input_destroy(input);
    CHECK(wh_window_destroy(window) == WH_OK);
    CHECK(wh_context_destroy(context) == WH_OK);
    return EXIT_SUCCESS;
}
