#include <libcocoa/box.h>
#include <libcocoa/libcocoa.h>
#include <libcocoa/views.h>

#include <math.h>
#include <stdio.h>
#include <stdlib.h>

#define CHECK(condition) do { \
    if (!(condition)) { \
        fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #condition); \
        return EXIT_FAILURE; \
    } \
} while (0)

int main(void)
{
    libcocoa_ref pool = libcocoa_pool_create();
    CHECK(NSApplication_sharedApplication());
    CHECK(!libcocoa_box_create("\xff", NULL));
    libcocoa_ref content = libcocoa_view_create(0, 0, 100, 60);
    libcocoa_ref box = libcocoa_box_create("表示オプション", content);
    CHECK(content && box && libcocoa_box_content(box) == content);
    CHECK(!libcocoa_box_create("Already attached", content));
    libcocoa_release(content);
    CHECK(libcocoa_box_content(box) == content);
    id title = ((id (*)(id, SEL))objc_msgSend)((id)box, sel_registerName("title"));
    CHECK(libcocoa_string_equal((libcocoa_ref)title, libcocoa_string_from_utf8("表示オプション")));
    libcocoa_ref blank = libcocoa_box_create("", NULL);
    CHECK(blank && libcocoa_box_content(blank));
    libcocoa_release(blank);
    CHECK(!libcocoa_box_set_title_position(content, LIBCOCOA_BOX_TITLE_AT_BOTTOM));
    CHECK(libcocoa_box_set_title_position(box, LIBCOCOA_BOX_TITLE_AT_BOTTOM));
    CHECK(!libcocoa_box_set_title_position(box, (libcocoa_box_title_position)99));
    SEL title_position = sel_registerName("titlePosition");
    CHECK(((NSUInteger (*)(id, SEL))objc_msgSend)((id)box, title_position) == 5);
    CHECK(libcocoa_box_set_title_position(box, LIBCOCOA_BOX_TITLE_HIDDEN));
    CHECK(libcocoa_box_content(box) == content);
    CHECK(!libcocoa_box_set_content_margins(content, 5, 5));
    CHECK(libcocoa_box_set_content_margins(box, 21, 12));
    CHECK(!libcocoa_box_set_content_margins(box, INFINITY, 1));
    CHECK(!libcocoa_box_set_content_margins(box, 10, -1));
    CGSize margins = ((CGSize (*)(id, SEL))objc_msgSend)((id)box, sel_registerName("contentViewMargins"));
    CHECK(margins.width == 21 && margins.height == 12 && libcocoa_box_content(box) == content);
    CHECK(!libcocoa_box_set_title(NULL, "Title"));
    CHECK(libcocoa_box_set_title(box, "用紙設定"));
    CHECK(!libcocoa_box_set_title(box, "\xff") && !libcocoa_box_set_title(box, NULL));
    id renamed = ((id (*)(id, SEL))objc_msgSend)((id)box, sel_registerName("title"));
    CHECK(libcocoa_string_equal((libcocoa_ref)renamed, libcocoa_string_from_utf8("用紙設定")));
    CHECK(libcocoa_box_content(box) == content);
    CHECK(((NSUInteger (*)(id, SEL))objc_msgSend)((id)box, title_position) == 0);
    libcocoa_release(box);
    libcocoa_pool_drain(pool);
    return EXIT_SUCCESS;
}
