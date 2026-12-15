#include <libcocoa/libcocoa.h>
#include <libcocoa/path_control.h>

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(condition) do { \
    if (!(condition)) { \
        fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #condition); \
        return EXIT_FAILURE; \
    } \
} while (0)

static libcocoa_ref file_url(libcocoa_ref control)
{
    return (libcocoa_ref)((id (*)(id, SEL))objc_msgSend)((id)control, sel_registerName("URL"));
}

static void ignore_action(void *context)
{
    (void)context;
}

int main(void)
{
    libcocoa_ref pool = libcocoa_pool_create();
    CHECK(NSApplication_sharedApplication());
    libcocoa_ref web = libcocoa_url_from_string(libcocoa_string_from_utf8("https://example.invalid/"));
    CHECK(!libcocoa_path_control_create(web));
    libcocoa_ref control = libcocoa_path_control_create(NULL);
    CHECK(control && !file_url(control));
    char placeholder[] = "パスを選択";
    CHECK(libcocoa_path_control_set_placeholder(control, placeholder));
    memset(placeholder, 'x', sizeof(placeholder) - 1);
    CHECK(!libcocoa_path_control_set_placeholder(control, "\xff"));
    id (*get_object)(id, SEL) = (id (*)(id, SEL))objc_msgSend;
    SEL get_placeholder = sel_registerName("placeholderString");
    CHECK(strcmp(NSString_UTF8String(get_object((id)control, get_placeholder)), "パスを選択") == 0);
    CHECK(libcocoa_path_control_set_placeholder(control, NULL));
    CHECK(!get_object((id)control, get_placeholder) && !file_url(control));
    libcocoa_ref folder = libcocoa_url_from_path(libcocoa_string_from_utf8("/Applications"));
    CHECK(libcocoa_path_control_set_file(control, folder));
    SEL style = sel_registerName("pathStyle");
    NSUInteger (*get_style)(id, SEL) = (NSUInteger (*)(id, SEL))objc_msgSend;
    CHECK(libcocoa_path_control_set_style(control, LIBCOCOA_PATH_STYLE_POPUP));
    CHECK(get_style((id)control, style) == 2);
    CHECK(!libcocoa_path_control_set_style(control, (libcocoa_path_style)99));
    CHECK(get_style((id)control, style) == 2);
    CHECK(libcocoa_path_control_set_style(control, LIBCOCOA_PATH_STYLE_COMPONENTS));
    CHECK(get_style((id)control, style) == 0);
    CHECK(!libcocoa_path_control_set_file(control, web));
    CHECK(libcocoa_string_equal(libcocoa_url_path(file_url(control)), libcocoa_url_path(folder)));
    CHECK(!libcocoa_path_control_clicked_file(control));
    CHECK(libcocoa_path_control_set_callback(control, ignore_action, NULL));
    CHECK(libcocoa_path_control_set_callback(control, NULL, NULL));
    CHECK(!((SEL (*)(id, SEL))objc_msgSend)((id)control, sel_registerName("action")));
    CHECK(libcocoa_path_control_set_file(control, NULL));
    CHECK(!file_url(control));
    libcocoa_release(control);
    libcocoa_pool_drain(pool);
    return EXIT_SUCCESS;
}
