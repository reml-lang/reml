#include <libcocoa/libcocoa.h>
#include <libcocoa/windows.h>

#include <stdio.h>
#include <stdlib.h>

#define CHECK(condition) do { \
    if (!(condition)) { \
        fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #condition); \
        return EXIT_FAILURE; \
    } \
} while (0)

static libcocoa_ref window_text(libcocoa_ref window, const char *selector)
{
    return (libcocoa_ref)((id (*)(id, SEL))objc_msgSend)((id)window, sel_registerName(selector));
}

int main(void)
{
    libcocoa_ref pool = libcocoa_pool_create();
    CHECK(NSApplication_sharedApplication());
    libcocoa_ref window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 260, 110, "Files");
    CHECK(window);
    CHECK(!libcocoa_window_set_subtitle(NULL, "Ignored"));
    char text[] = "A · ファイル";
    CHECK(libcocoa_window_set_subtitle(window, text));
    text[0] = 'B';
    CHECK(!libcocoa_window_set_subtitle(window, "\xff"));
    CHECK(libcocoa_string_equal(window_text(window, "subtitle"), libcocoa_string_from_utf8("A · ファイル")));
    CHECK(libcocoa_string_equal(window_text(window, "title"), libcocoa_string_from_utf8("Files")));
    CHECK(libcocoa_window_set_subtitle(window, NULL));
    CHECK(libcocoa_string_equal(window_text(window, "subtitle"), libcocoa_string_from_utf8("")));
    libcocoa_release(window);
    libcocoa_pool_drain(pool);
    return EXIT_SUCCESS;
}
