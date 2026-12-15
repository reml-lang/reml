/* Placing views and taking over keys in a text field. */
#include "libcocoa/entry.h"
#include "libcocoa/input_view.h"
#include "libcocoa/interface.h"
#include "libcocoa/views.h"
#include "libcocoa/windows.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(condition) \
    do { \
        if (!(condition)) { \
            fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #condition); \
            exit(EXIT_FAILURE); \
        } \
    } while (0)

static char last[64];
static unsigned held;
static int calls;

static bool command(void *context, const char *selector, unsigned modifiers)
{
    CHECK(context == &calls);
    snprintf(last, sizeof(last), "%s", selector);
    held = modifiers;
    ++calls;
    return strcmp(selector, "insertTab:") != 0;
}

static void press(libcocoa_ref window, const char *characters, uint16_t code)
{
    libcocoa_ref event = libcocoa_key_down_event(window, characters, code);
    CHECK(event && libcocoa_window_send_event(window, event));
    libcocoa_release(event);
}

int main(void)
{
    CHECK(libcocoa_application_initialize());
    libcocoa_ref window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 400, 300, "find controls");
    CHECK(window);
    libcocoa_ref content = libcocoa_window_content(window);
    libcocoa_ref field = libcocoa_control_entry("", 0);
    CHECK(field);

    CHECK(!libcocoa_view_place(field, 0, 0, 10, 10)); /* Not attached yet. */
    libcocoa_view_attach(field, content);
    CHECK(libcocoa_view_place(field, 10, 20, 200, 24));
    CHECK(!libcocoa_view_place(field, 10, 20, -1, 24));

    CHECK(!libcocoa_entry_set_command_callback(content, command, &calls));
    CHECK(libcocoa_entry_set_command_callback(field, command, &calls));
    libcocoa_window_present(window, NULL, true);
    CHECK(libcocoa_entry_set_text(field, "abc"));
    CHECK(libcocoa_entry_select_all(field));

    press(window, "\r", 36);
    CHECK(calls == 1 && !strcmp(last, "insertNewline:") && !held);
    press(window, "\x1b", 53);
    CHECK(calls == 2 && !strcmp(last, "cancelOperation:"));

    /* Clearing the callback restores the standard behaviour. */
    CHECK(libcocoa_entry_set_command_callback(field, NULL, NULL));
    press(window, "\x1b", 53);
    CHECK(calls == 2);

    libcocoa_window_close(window);
    libcocoa_release(field);
    libcocoa_release(window);
    return EXIT_SUCCESS;
}
