#include <libcocoa/libcocoa.h>
#include <libcocoa/recent_documents.h>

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
    libcocoa_ref temporary = libcocoa_pool_create();
    libcocoa_ref snapshot = libcocoa_recent_documents_copy();
    CHECK(snapshot);
    libcocoa_pool_drain(temporary);
    CHECK(((BOOL (*)(id, SEL, Class))objc_msgSend)((id)snapshot,
        sel_registerName("isKindOfClass:"), objc_getClass("NSArray")));
    libcocoa_ref name = libcocoa_string_from_utf8("https://example.invalid/recent");
    CHECK(!libcocoa_recent_documents_note_file(NULL));
    CHECK(!libcocoa_recent_documents_note_file(name));
    CHECK(!libcocoa_recent_documents_note_file(libcocoa_url_from_string(name)));
    libcocoa_ref after = libcocoa_recent_documents_copy();
    CHECK(libcocoa_array_count(after) == libcocoa_array_count(snapshot));
    libcocoa_release(after);
    libcocoa_release(snapshot);
    libcocoa_pool_drain(pool);
    return EXIT_SUCCESS;
}
