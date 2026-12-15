#include <libcocoa/libcocoa.h>
#include <libcocoa/popover.h>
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
    libcocoa_ref content = libcocoa_view_create(0, 0, 200, 95);
    libcocoa_ref anchor = libcocoa_view_create(0, 0, 60, 24);
    CHECK(content && anchor);
    CHECK(!libcocoa_popover_create(content, 0, 100));
    CHECK(!libcocoa_popover_create(content, 200, INFINITY));
    libcocoa_view_attach(content, anchor);
    CHECK(!libcocoa_popover_create(content, 200, 95));
    libcocoa_view_detach(content);

    libcocoa_ref popover = libcocoa_popover_create(content, 200, 95);
    CHECK(popover && !libcocoa_popover_is_shown(popover));
    CHECK(!libcocoa_popover_set_content_size(anchor, 300, 110));
    CHECK(libcocoa_popover_set_content_size(popover, 300, 110));
    CHECK(!libcocoa_popover_set_content_size(popover, 300, NAN));
    CHECK(!libcocoa_popover_set_content_size(popover, 0, 100));
    CGSize size = ((CGSize (*)(id, SEL))objc_msgSend)((id)popover, sel_registerName("contentSize"));
    CHECK(size.width == 300 && size.height == 110);
    BOOL (*get_flag)(id, SEL) = (BOOL (*)(id, SEL))objc_msgSend;
    SEL animates = sel_registerName("animates");
    CHECK(!libcocoa_popover_set_animates(anchor, false));
    CHECK(libcocoa_popover_set_animates(popover, false));
    CHECK(!get_flag((id)popover, animates));
    CHECK(libcocoa_popover_set_animates(popover, true));
    CHECK(get_flag((id)popover, animates));
    SEL behavior = sel_registerName("behavior");
    CHECK(((NSInteger (*)(id, SEL))objc_msgSend)((id)popover, behavior) == 1);
    CHECK(libcocoa_popover_set_behavior(popover, LIBCOCOA_POPOVER_SEMITRANSIENT));
    CHECK(!libcocoa_popover_set_behavior(popover, (libcocoa_popover_behavior)99));
    CHECK(((NSInteger (*)(id, SEL))objc_msgSend)((id)popover, behavior) == 2);
    CHECK(libcocoa_popover_set_behavior(popover, LIBCOCOA_POPOVER_APPLICATION_DEFINED));
    CHECK(((NSInteger (*)(id, SEL))objc_msgSend)((id)popover, behavior) == 0);
    libcocoa_release(content);
    id controller = ((id (*)(id, SEL))objc_msgSend)((id)popover, ObjC_selRegisterName("contentViewController"));
    CHECK(controller);
    CHECK(((id (*)(id, SEL))objc_msgSend)(controller, ObjC_selRegisterName("view")) == (id)content);
    CHECK(!libcocoa_popover_show(popover, anchor));
    CHECK(!libcocoa_popover_show_at_edge(popover, anchor, LIBCOCOA_POPOVER_BELOW));
    CHECK(!libcocoa_popover_show_at_edge(popover, anchor, (libcocoa_popover_edge)99));
    CHECK(!libcocoa_popover_show(popover, NULL));
    CHECK(!libcocoa_popover_show_relative_to_rect(popover, anchor, LIBCOCOA_POPOVER_BELOW, 4, 4, 12, 12));
    CHECK(!libcocoa_popover_show_relative_to_rect(popover, anchor, LIBCOCOA_POPOVER_BELOW, INFINITY, 0, 10, 10));
    CHECK(!libcocoa_popover_show_relative_to_rect(popover, anchor, LIBCOCOA_POPOVER_BELOW, 0, 0, 0, 10));
    libcocoa_popover_close(popover);
    CHECK(!libcocoa_popover_is_shown(popover));
    CHECK(libcocoa_popover_set_content(popover, content));
    CHECK(!libcocoa_popover_set_content(popover, NULL));
    libcocoa_ref replacement = libcocoa_view_create(0, 0, 45, 25);
    CHECK(replacement);
    libcocoa_view_attach(replacement, anchor);
    CHECK(!libcocoa_popover_set_content(popover, replacement));
    libcocoa_view_detach(replacement);
    CHECK(libcocoa_popover_set_content(popover, replacement));
    libcocoa_release(replacement);
    controller = ((id (*)(id, SEL))objc_msgSend)((id)popover, ObjC_selRegisterName("contentViewController"));
    CHECK(((id (*)(id, SEL))objc_msgSend)(controller, ObjC_selRegisterName("view")) == (id)replacement);
    size = ((CGSize (*)(id, SEL))objc_msgSend)((id)popover, sel_registerName("contentSize"));
    CHECK(size.width == 300 && size.height == 110);
    libcocoa_release(popover);
    libcocoa_release(anchor);
    libcocoa_pool_drain(pool);
    return EXIT_SUCCESS;
}
