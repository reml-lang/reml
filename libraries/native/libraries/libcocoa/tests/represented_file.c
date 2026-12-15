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

static libcocoa_ref represented_file(libcocoa_ref window)
{
    return (libcocoa_ref)((id (*)(id, SEL))objc_msgSend)((id)window, sel_registerName("representedURL"));
}

int main(void)
{
    libcocoa_ref pool = libcocoa_pool_create();
    CHECK(NSApplication_sharedApplication());
    libcocoa_ref window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 280, 160, "Preview");
    CHECK(window && !represented_file(window));

    libcocoa_ref temporary = libcocoa_pool_create();
    const char *path = "/private/tmp/プレビュー 画像.png";
    libcocoa_ref file = libcocoa_url_from_path(libcocoa_string_from_utf8(path));
    CHECK(file && !libcocoa_window_set_represented_file(NULL, file));
    CHECK(libcocoa_window_set_represented_file(window, file));
    libcocoa_pool_drain(temporary);

    libcocoa_ref web = libcocoa_url_from_string(libcocoa_string_from_utf8("https://example.invalid/"));
    CHECK(web && !libcocoa_window_set_represented_file(window, web));
    CHECK(!libcocoa_window_set_represented_file(window, libcocoa_string_from_utf8(path)));
    CFStringRef retained_path = (CFStringRef)libcocoa_url_path(represented_file(window));
    CHECK(retained_path &&
        CFStringCompare(retained_path, (CFStringRef)libcocoa_string_from_utf8(path),
                        kCFCompareNonliteral) == kCFCompareEqualTo);
    libcocoa_ref directory = libcocoa_url_from_path(libcocoa_string_from_utf8("/private/tmp"));
    CHECK(libcocoa_window_set_represented_file(window, directory));
    CHECK(libcocoa_string_equal(libcocoa_url_path(represented_file(window)), libcocoa_url_path(directory)));
    CHECK(libcocoa_window_set_represented_file(window, NULL));
    CHECK(!represented_file(window));

    libcocoa_release(window);
    libcocoa_pool_drain(pool);
    return EXIT_SUCCESS;
}
