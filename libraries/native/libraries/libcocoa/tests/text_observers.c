#include <libcocoa/interface.h>
#include <libcocoa/libcocoa.h>
#include <libcocoa/text_editor.h>

#include <stdio.h>
#include <stdlib.h>

#define CHECK(condition) do { \
    if (!(condition)) { \
        fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #condition); \
        return EXIT_FAILURE; \
    } \
} while (0)

typedef struct {
    libcocoa_ref editor;
    unsigned calls;
    bool removed;
} Observation;

static void handler(void *context)
{
    Observation *observation = context;
    ++observation->calls;
    observation->removed = libcocoa_text_editor_set_selection_callback(observation->editor, NULL, NULL);
}

static void count(void *context)
{
    ++*(unsigned *)context;
}

int main(void)
{
    libcocoa_ref pool = libcocoa_pool_create();
    CHECK(NSApplication_sharedApplication());
    libcocoa_ref first, second;
    libcocoa_ref first_scroll = libcocoa_text_editor_create(&first);
    libcocoa_ref second_scroll = libcocoa_text_editor_create(&second);
    CHECK(first_scroll && second_scroll);
    libcocoa_text_log_write(first, "first", false);
    libcocoa_text_log_write(second, "second", false);
    Observation original = {.editor = first}, replacement = {.editor = first};
    CHECK(!libcocoa_text_editor_set_selection_callback(NULL, handler, &original));
    CHECK(libcocoa_text_editor_set_selection_callback(first, handler, &original));
    CHECK(libcocoa_text_editor_set_selection_callback(first, handler, &replacement));
    CHECK(libcocoa_text_editor_select(second, (libcocoa_text_range){1, 1}));
    CHECK(!original.calls && !replacement.calls);
    CHECK(libcocoa_text_editor_select(first, (libcocoa_text_range){1, 1}));
    CHECK(!original.calls && replacement.calls == 1 && replacement.removed);
    CHECK(libcocoa_text_editor_select(first, (libcocoa_text_range){0, 0}));
    CHECK(replacement.calls == 1);
    unsigned selection_calls = 0, change_calls = 0;
    CHECK(libcocoa_text_editor_set_selection_callback(first, count, &selection_calls));
    CHECK(libcocoa_text_editor_set_change_callback(first, count, &change_calls));
    CHECK(libcocoa_text_editor_select(first, (libcocoa_text_range){1, 0}));
    CHECK(selection_calls == 1 && change_calls == 0);
    libcocoa_ref snapshot = libcocoa_text_editor_copy_text(first);
    CHECK(snapshot);
    CHECK(libcocoa_text_editor_replace_selection(second, "Other"));
    CHECK(change_calls == 0);
    CHECK(libcocoa_text_editor_replace_selection(first, "X"));
    CHECK(change_calls == 1);
    CHECK(libcocoa_string_equal(snapshot, libcocoa_string_from_utf8("first")));
    libcocoa_release(snapshot);
    CHECK(libcocoa_text_editor_set_change_callback(first, NULL, NULL));
    CHECK(libcocoa_text_editor_replace_selection(first, "Y"));
    CHECK(change_calls == 1);
    unsigned before = selection_calls;
    CHECK(libcocoa_text_editor_select(first, (libcocoa_text_range){0, 0}));
    CHECK(selection_calls == before + 1);
    CHECK(libcocoa_text_editor_set_selection_callback(first, NULL, NULL));
    libcocoa_release(second_scroll);
    libcocoa_release(first_scroll);
    libcocoa_pool_drain(pool);
    return EXIT_SUCCESS;
}
