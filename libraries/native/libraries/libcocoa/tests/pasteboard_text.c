#include <libcocoa/pasteboard.h>

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(condition) do { \
    if (!(condition)) { \
        fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #condition); \
        return EXIT_FAILURE; \
    } \
} while (0)

static bool hasText(libcocoa_ref board, const char *expected) {
    const char *text = libcocoa_string_utf8(libcocoa_pasteboard_read_text(board));
    return text != NULL && strcmp(text, expected) == 0;
}

static int testText(libcocoa_ref board) {
    CHECK(libcocoa_pasteboard_read_text(NULL) == NULL);
    CHECK(!libcocoa_pasteboard_write_text(NULL, "text"));
    CHECK(libcocoa_pasteboard_read_text(board) == NULL);
    const char *text = "日本語 🍵\nsecond line";
    CHECK(libcocoa_pasteboard_write_text(board, text));
    CHECK(hasText(board, text));

    int64_t changeCount = libcocoa_pasteboard_change_count(board);
    CHECK(!libcocoa_pasteboard_write_text(board, NULL));
    CHECK(!libcocoa_pasteboard_write_text(board, "\xff"));
    CHECK(libcocoa_pasteboard_change_count(board) == changeCount);
    CHECK(hasText(board, text));

    CHECK(libcocoa_pasteboard_write_text(board, ""));
    CHECK(hasText(board, ""));
    CHECK(libcocoa_array_count(libcocoa_pasteboard_items(board)) == 1);

    libcocoa_ref textType = libcocoa_string_from_utf8("public.utf8-plain-text");
    const libcocoa_ref items[] = {libcocoa_pasteboard_item(), libcocoa_pasteboard_item()};
    CHECK(libcocoa_pasteboard_set_string(items[0], libcocoa_string_from_utf8("first"), textType));
    CHECK(libcocoa_pasteboard_set_string(items[1], libcocoa_string_from_utf8("second"), textType));
    libcocoa_pasteboard_clear(board);
    CHECK(libcocoa_pasteboard_write(board, libcocoa_array_create(items, 2)));
    CHECK(hasText(board, "first\nsecond"));

    libcocoa_ref binary = libcocoa_pasteboard_item();
    CHECK(libcocoa_pasteboard_item_set_data(binary, libcocoa_data_create("data", 4),
        libcocoa_string_from_utf8("org.libcocoa.test-binary")));
    libcocoa_pasteboard_clear(board);
    CHECK(libcocoa_pasteboard_write(board, libcocoa_array_create(&binary, 1)));
    CHECK(libcocoa_pasteboard_read_text(board) == NULL);
    return EXIT_SUCCESS;
}

static int testFiles(libcocoa_ref board) {
    libcocoa_ref first = libcocoa_url_from_path(libcocoa_string_from_utf8("/tmp/first file"));
    libcocoa_ref last = libcocoa_url_from_path(libcocoa_string_from_utf8("/tmp/日本語"));
    libcocoa_ref web = libcocoa_url_from_string(libcocoa_string_from_utf8("https://example.invalid/"));
    const libcocoa_ref files[] = {first, last};
    libcocoa_ref urls = libcocoa_array_create(files, 2);
    CHECK(libcocoa_pasteboard_read_file_urls(NULL) == NULL);
    CHECK(libcocoa_array_count(libcocoa_pasteboard_read_file_urls(board)) == 0);
    CHECK(libcocoa_pasteboard_write_file_urls(board, urls));
    libcocoa_ref result = libcocoa_pasteboard_read_file_urls(board);
    CHECK(libcocoa_array_count(result) == 2);
    CHECK(libcocoa_string_equal(libcocoa_url_path(libcocoa_array_at(result, 0)), libcocoa_url_path(first)));
    CHECK(libcocoa_string_equal(libcocoa_url_path(libcocoa_array_at(result, 1)), libcocoa_url_path(last)));

    int64_t change = libcocoa_pasteboard_change_count(board);
    const libcocoa_ref mixed[] = {first, web, last};
    libcocoa_ref items = libcocoa_array_create(mixed, 3);
    CHECK(!libcocoa_pasteboard_write_file_urls(board, items));
    CHECK(!libcocoa_pasteboard_write_file_urls(board, libcocoa_array_create(NULL, 0)));
    CHECK(libcocoa_pasteboard_change_count(board) == change);
    libcocoa_pasteboard_clear(board);
    CHECK(libcocoa_pasteboard_write(board, items));
    result = libcocoa_pasteboard_read_file_urls(board);
    CHECK(libcocoa_array_count(result) == 2);
    CHECK(libcocoa_string_equal(libcocoa_url_path(libcocoa_array_at(result, 0)), libcocoa_url_path(first)));
    CHECK(libcocoa_string_equal(libcocoa_url_path(libcocoa_array_at(result, 1)), libcocoa_url_path(last)));
    return EXIT_SUCCESS;
}

int main(void) {
    libcocoa_ref pool = libcocoa_pool_create();
    libcocoa_ref board = libcocoa_pasteboard_unique();
    CHECK(board != NULL);
    int result = testText(board);
    if (result == EXIT_SUCCESS) {
        result = testFiles(board);
    }
    libcocoa_pasteboard_release_globally(board);
    libcocoa_pool_drain(pool);
    return result;
}
