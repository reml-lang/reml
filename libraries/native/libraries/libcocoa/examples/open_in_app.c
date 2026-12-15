#include <libcocoa/workspace.h>

#include <stdio.h>
#include <stdlib.h>

typedef struct {
    bool done;
    bool opened;
} OpenResult;

static void completed(void *context, libcocoa_ref app, const char *error_message)
{
    OpenResult *result = context;
    result->opened = app != NULL;
    if (result->opened) {
        puts("Opened in the specified application.");
    } else {
        fprintf(stderr, "%s\n", error_message ? error_message : "The application could not open the URLs.");
    }
    result->done = true;
}

static libcocoa_ref make_urls(char **arguments, size_t count)
{
    libcocoa_ref *items = calloc(count, sizeof(*items));
    if (!items) {
        return NULL;
    }
    for (size_t index = 0; index < count; ++index) {
        libcocoa_ref text = libcocoa_string_from_utf8(arguments[index]);
        items[index] = text ? libcocoa_url_from_string(text) : NULL;
        if (!items[index]) {
            free(items);
            return NULL;
        }
    }
    libcocoa_ref array = libcocoa_array_create(items, count);
    free(items);
    return array;
}

int main(int argc, char **argv)
{
    if (argc < 3) {
        fputs("Usage: open_in_app APP_PATH ABSOLUTE_URL [ABSOLUTE_URL ...]\n", stderr);
        return EXIT_FAILURE;
    }

    OpenResult result = {0};
    libcocoa_ref pool = libcocoa_pool_create();
    libcocoa_ref path = libcocoa_string_from_utf8(argv[1]);
    libcocoa_ref app = path ? libcocoa_url_from_path(path) : NULL;
    libcocoa_ref urls = make_urls(argv + 2, (size_t)(argc - 2));
    bool submitted = libcocoa_workspace_open_urls_in_app(urls, app, completed, &result);
    libcocoa_pool_drain(pool);
    if (!submitted) {
        fputs("Could not submit the open request. Check the URLs and macOS version.\n", stderr);
        return EXIT_FAILURE;
    }

    while (!result.done) {
        libcocoa_run_loop_step(0.1);
    }
    return result.opened ? EXIT_SUCCESS : EXIT_FAILURE;
}
