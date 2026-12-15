#include <libcocoa/workspace.h>

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static bool print_handler(libcocoa_ref url) {
    libcocoa_ref app = libcocoa_workspace_default_app_url(url);
    const char *path = libcocoa_string_utf8(libcocoa_url_path(app));
    if (!path) {
        fputs("Could not resolve a default application.\n", stderr);
        return false;
    }
    return puts(path) >= 0;
}

int main(int argc, char **argv) {
    bool handler_only = argc == 3 && strcmp(argv[1], "--handler") == 0;
    if (argc != 2 && !handler_only) {
        fputs("Usage: open_location [--handler] ABSOLUTE_URL\n", stderr);
        return EXIT_FAILURE;
    }

    libcocoa_ref pool = libcocoa_pool_create();
    libcocoa_ref text = libcocoa_string_from_utf8(argv[argc - 1]);
    libcocoa_ref url = text == NULL ? NULL : libcocoa_url_from_string(text);
    bool succeeded = handler_only ? print_handler(url) : libcocoa_workspace_open_url(url);
    if (!handler_only && !succeeded) {
        fputs("Could not open the URL.\n", stderr);
    }
    libcocoa_pool_drain(pool);
    return succeeded ? EXIT_SUCCESS : EXIT_FAILURE;
}
