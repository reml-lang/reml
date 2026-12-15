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

int main(void)
{
    libcocoa_ref pool = libcocoa_pool_create();
    CHECK(NSApplication_sharedApplication());
    libcocoa_ref window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 240, 100, "Document");
    CHECK(window && !libcocoa_window_document_edited(window));
    CHECK(!libcocoa_window_set_document_edited(NULL, true));
    CHECK(!libcocoa_window_set_document_edited(libcocoa_string_from_utf8("Not a window"), true));
    CHECK(libcocoa_window_set_document_edited(window, true));
    CHECK(libcocoa_window_document_edited(window));
    CHECK(libcocoa_window_set_document_edited(window, false));
    CHECK(!libcocoa_window_document_edited(window));
    libcocoa_release(window);
    libcocoa_pool_drain(pool);
    return EXIT_SUCCESS;
}
