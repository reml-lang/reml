#include <libcocoa/pasteboard.h>

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static bool printText(libcocoa_ref board) {
    libcocoa_ref text = libcocoa_pasteboard_read_text(board);
    if (text == NULL) {
        fputs("No plain text on the pasteboard.\n", stderr);
        return false;
    }
    libcocoa_ref data = libcocoa_string_utf8_data(text);
    if (data == NULL) {
        return false;
    }
    size_t size = 0;
    const void *bytes = libcocoa_data_bytes(data, &size);
    return (size == 0 || fwrite(bytes, 1, size, stdout) == size) && fflush(stdout) == 0;
}

static bool copyText(libcocoa_ref board, const char *text) {
    if (libcocoa_pasteboard_write_text(board, text)) {
        return true;
    }
    fputs("Could not write plain text to the pasteboard.\n", stderr);
    return false;
}

int main(int argc, char **argv) {
    libcocoa_ref pool = libcocoa_pool_create();
    bool success = false;
    if (argc == 1) {
        libcocoa_ref board = libcocoa_pasteboard_unique();
        success = copyText(board, "コピー 🍵\nSecond line\n") && printText(board);
        libcocoa_pasteboard_release_globally(board);
    } else if (argc == 3 && strcmp(argv[1], "copy") == 0) {
        success = copyText(libcocoa_pasteboard_general(), argv[2]);
    } else if (argc == 2 && strcmp(argv[1], "paste") == 0) {
        success = printText(libcocoa_pasteboard_general());
    } else {
        fputs("Usage: pasteboard_text [copy TEXT | paste]\n", stderr);
    }
    libcocoa_pool_drain(pool);
    return success ? EXIT_SUCCESS : EXIT_FAILURE;
}
