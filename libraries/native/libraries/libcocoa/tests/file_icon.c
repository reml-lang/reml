#include <libcocoa/image_view.h>
#include <libcocoa/workspace.h>
#include <libcocoa/libcocoa.h>

#include <stdio.h>
#include <stdlib.h>

#define CHECK(condition) do { \
    if (!(condition)) { \
        fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #condition); \
        return EXIT_FAILURE; \
    } \
} while (0)

static id current_image(libcocoa_ref view)
{
    return ((id (*)(id, SEL))objc_msgSend)((id)view, sel_registerName("image"));
}

int main(void)
{
    libcocoa_ref pool = libcocoa_pool_create();
    CHECK(NSApplication_sharedApplication());
    libcocoa_ref view = libcocoa_image_view_create();
    CHECK(view);
    libcocoa_ref temporary = libcocoa_pool_create();
    libcocoa_ref url = libcocoa_url_from_path(libcocoa_string_from_utf8("/Applications"));
    libcocoa_ref icon = libcocoa_workspace_file_icon(url);
    CHECK(icon && libcocoa_image_view_set_image(view, icon));
    libcocoa_pool_drain(temporary);
    id displayed = current_image(view);
    CHECK(((BOOL (*)(id, SEL))objc_msgSend)(displayed, sel_registerName("isValid")));
    libcocoa_ref web = libcocoa_url_from_string(libcocoa_string_from_utf8("https://example.invalid/"));
    CHECK(!libcocoa_workspace_file_icon(web));
    CHECK(!libcocoa_workspace_file_icon(NULL));
    CHECK(!libcocoa_image_view_set_image(view, web));
    CHECK(current_image(view) == displayed);
    CHECK(libcocoa_image_view_set_image(view, NULL));
    CHECK(!current_image(view));
    libcocoa_release(view);
    libcocoa_pool_drain(pool);
    return EXIT_SUCCESS;
}
