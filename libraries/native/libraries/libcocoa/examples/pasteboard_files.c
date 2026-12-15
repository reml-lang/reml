#include <libcocoa/pasteboard.h>

#include <stdio.h>
#include <stdlib.h>

static bool round_trip(libcocoa_ref board, char **arguments, size_t count)
{
    libcocoa_ref *items = calloc(count, sizeof(*items));
    if (!items) {
        return false;
    }
    for (size_t index = 0; index < count; ++index) {
        libcocoa_ref path = libcocoa_string_from_utf8(arguments[index]);
        items[index] = path ? libcocoa_url_from_path(path) : NULL;
        if (!items[index]) {
            free(items);
            return false;
        }
    }
    libcocoa_ref urls = libcocoa_array_create(items, count);
    free(items);
    if (!libcocoa_pasteboard_write_file_urls(board, urls)) {
        return false;
    }
    libcocoa_ref result = libcocoa_pasteboard_read_file_urls(board);
    if (libcocoa_array_count(result) != count) {
        return false;
    }
    for (size_t index = 0; index < count; ++index) {
        const char *path = libcocoa_string_utf8(libcocoa_url_path(libcocoa_array_at(result, index)));
        if (!path || puts(path) < 0) {
            return false;
        }
    }
    return fflush(stdout) == 0;
}

int main(int argc, char **argv)
{
    if (argc < 2) {
        fputs("Usage: pasteboard_files PATH [PATH ...]\n", stderr);
        return EXIT_FAILURE;
    }
    libcocoa_ref pool = libcocoa_pool_create();
    libcocoa_ref board = libcocoa_pasteboard_unique();
    bool success = board && round_trip(board, argv + 1, (size_t)(argc - 1));
    libcocoa_pasteboard_release_globally(board);
    libcocoa_pool_drain(pool);
    if (!success) {
        fputs("Could not round-trip file URLs.\n", stderr);
    }
    return success ? EXIT_SUCCESS : EXIT_FAILURE;
}
