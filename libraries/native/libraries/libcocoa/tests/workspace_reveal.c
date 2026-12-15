#include <libcocoa/workspace.h>
#include <libcocoa/common/types.h>

#include <stdio.h>
#include <stdlib.h>

#define CHECK(condition) do { \
    if (!(condition)) { \
        fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #condition); \
        return EXIT_FAILURE; \
    } \
} while (0)

static libcocoa_ref received;
static unsigned requests;

static void capture_urls(id workspace, SEL command, id urls)
{
    (void)workspace;
    (void)command;
    received = libcocoa_retain((libcocoa_ref)urls);
    ++requests;
}

int main(void)
{
    libcocoa_ref pool = libcocoa_pool_create();
    SEL reveal = sel_registerName("activateFileViewerSelectingURLs:");
    Method method = class_getInstanceMethod(objc_getClass("NSWorkspace"), reveal);
    CHECK(method);
    IMP original = method_setImplementation(method, (IMP)capture_urls);
    libcocoa_ref files[] = {
        libcocoa_url_from_path(libcocoa_string_from_utf8("/tmp/First item")),
        libcocoa_url_from_path(libcocoa_string_from_utf8("/tmp/二番目")),
    };
    libcocoa_ref wrong[] = {
        files[0], libcocoa_url_from_string(libcocoa_string_from_utf8("https://example.invalid/")),
    };
    CHECK(!libcocoa_workspace_reveal_file_urls(NULL));
    CHECK(!libcocoa_workspace_reveal_file_urls(files[0]));
    CHECK(!libcocoa_workspace_reveal_file_urls(libcocoa_array_create(NULL, 0)));
    CHECK(!libcocoa_workspace_reveal_file_urls(libcocoa_array_create(wrong, 2)));
    CHECK(requests == 0);

    CHECK(libcocoa_workspace_reveal_file_urls(libcocoa_array_create(files, 2)));
    CHECK(requests == 1 && libcocoa_array_count(received) == 2);
    CHECK(libcocoa_array_at(received, 0) == files[0]);
    CHECK(libcocoa_array_at(received, 1) == files[1]);
    method_setImplementation(method, original);
    libcocoa_release(received);
    libcocoa_pool_drain(pool);
    return EXIT_SUCCESS;
}
