#include <libcocoa/text_layout.h>
#include <libcocoa/windows.h>
#include <stdio.h>
#include <stdlib.h>

#define CHECK(expression) do { \
    if (!(expression)) { \
        fprintf(stderr, "line %d: %s\n", __LINE__, #expression); \
        exit(EXIT_FAILURE); \
    } \
} while (0)

int main(void)
{
    libcocoa_ref pool = libcocoa_pool_create();
    CHECK(libcocoa_application_initialize());
    libcocoa_ref layout = libcocoa_text_layout_create(17, 12, 22);
    CHECK(layout);
    const char text[] = "A😀B\nC";
    CHECK(libcocoa_text_layout_set_text(layout, text, sizeof(text) - 1, (libcocoa_text_range){1, 2}));
    CHECK(!libcocoa_text_layout_set_text(layout, text, sizeof(text) - 1, (libcocoa_text_range){6, 1}));
    const double height = libcocoa_text_layout_resize(layout, 220);

    libcocoa_text_range actual;
    libcocoa_text_rect emoji, caret, second_line;
    CHECK(libcocoa_text_layout_first_rect(layout, (libcocoa_text_range){1, 2}, &actual, &emoji));
    CHECK(actual.location == 1 && actual.length == 2 && emoji.width > 0 && emoji.height > 0);
    CHECK(libcocoa_text_layout_first_rect(layout, (libcocoa_text_range){1, 0}, &actual, &caret));
    CHECK(actual.location == 1 && !actual.length && caret.width == 1 && caret.height > 0);
    CHECK(libcocoa_text_layout_character(layout, caret.x, caret.y + caret.height / 2) == 1);
    CHECK(libcocoa_text_layout_first_rect(layout, (libcocoa_text_range){5, 1}, &actual, &second_line));
    CHECK(second_line.y > emoji.y && height > second_line.y);
    CHECK(libcocoa_text_layout_character(layout, 0, height + 1) == 6);
    CHECK(!libcocoa_text_layout_first_rect(layout, (libcocoa_text_range){6, 1}, &actual, &caret));
    CHECK(libcocoa_text_layout_set_text(layout, "", 0, (libcocoa_text_range){LIBCOCOA_TEXT_NOT_FOUND, 0}));
    CHECK(libcocoa_text_layout_first_rect(layout, (libcocoa_text_range){0, 0}, &actual, &caret));
    CHECK(caret.x == 12 && caret.y == 12 && caret.height == 22);
    libcocoa_release(layout);
    libcocoa_pool_drain(pool);
    return EXIT_SUCCESS;
}
