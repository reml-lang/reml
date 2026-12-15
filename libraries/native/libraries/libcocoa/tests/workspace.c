#include <libcocoa/workspace.h>

#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>

#define CHECK(condition) do { \
    if (!(condition)) { \
        fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #condition); \
        return EXIT_FAILURE; \
    } \
} while (0)

typedef struct {
    unsigned calls;
    bool failed_on_main;
} CallbackState;

static void completed(void *context, libcocoa_ref app, const char *error_message)
{
    CallbackState *state = context;
    ++state->calls;
    state->failed_on_main = app == NULL && error_message && *error_message &&
        libcocoa_is_main_thread();
}

int main(void) {
    libcocoa_ref pool = libcocoa_pool_create();
    libcocoa_ref relative = libcocoa_url_from_string(libcocoa_string_from_utf8("folder/file"));
    CHECK(relative != NULL && !libcocoa_workspace_open_url(NULL));
    CHECK(!libcocoa_workspace_open_url(relative));
    CHECK(!libcocoa_workspace_default_app_url(NULL));
    CHECK(!libcocoa_workspace_default_app_url(relative));
    /* Only what exists is moved to the Trash. */
    CHECK(!libcocoa_workspace_trash_file_url(NULL) && !libcocoa_workspace_trash_file_url(relative));
    CHECK(!libcocoa_workspace_trash_file_url(
        libcocoa_url_from_path(libcocoa_string_from_utf8("/tmp/libcocoa-workspace-no-such-file"))));

    char directory[] = "/tmp/libcocoa-workspace.XXXXXX";
    CHECK(mkdtemp(directory) != NULL);
    char missing[sizeof(directory) + sizeof("/Missing.app")];
    snprintf(missing, sizeof(missing), "%s/Missing.app", directory);
    libcocoa_ref app = libcocoa_url_from_path(libcocoa_string_from_utf8(missing));
    libcocoa_ref folder = libcocoa_url_from_path(libcocoa_string_from_utf8(directory));
    libcocoa_ref handler = libcocoa_workspace_default_app_url(folder);
    CHECK(!libcocoa_workspace_default_app_url(app));
    CHECK(handler && libcocoa_url_is_file(handler));
    const char *handler_path = libcocoa_string_utf8(libcocoa_url_path(handler));
    CHECK(handler_path && access(handler_path, F_OK) == 0);
    libcocoa_ref bad_urls = libcocoa_array_create(&relative, 1);
    libcocoa_ref document = libcocoa_url_from_path(libcocoa_string_from_utf8("/"));
    libcocoa_ref good_urls = libcocoa_array_create(&document, 1);
    CallbackState state = {0};
    CHECK(!libcocoa_workspace_open_urls_in_app(bad_urls, app, completed, &state));
    CHECK(!libcocoa_workspace_open_urls_in_app(good_urls, relative, completed, &state));
    CHECK(!libcocoa_workspace_open_urls_in_app(good_urls, app, NULL, &state));

    bool available = libcocoa_class_named("NSWorkspaceOpenConfiguration") != NULL;
    bool started = libcocoa_workspace_open_urls_in_app(good_urls, app, completed, &state);
    libcocoa_pool_drain(pool);
    CHECK(rmdir(directory) == 0);
    CHECK(started == available && state.calls == 0);
    if (started) {
        while (state.calls == 0) {
            libcocoa_run_loop_step(0.1);
        }
        CHECK(state.calls == 1 && state.failed_on_main);
    }
    return EXIT_SUCCESS;
}
