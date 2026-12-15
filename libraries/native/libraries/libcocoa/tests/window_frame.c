#include <libcocoa/libcocoa.h>
#include <libcocoa/interface.h>
#include <libcocoa/views.h>
#include <libcocoa/windows.h>

#include <stdio.h>
#include <math.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

#define CHECK(condition) do { \
    if (!(condition)) { \
        fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #condition); \
        return EXIT_FAILURE; \
    } \
} while (0)

static const char *autosave_name(libcocoa_ref window)
{
    id value = ((id (*)(id, SEL))objc_msgSend)((id)window, ObjC_selRegisterName("frameAutosaveName"));
    return NSString_UTF8String(value);
}

int main(void)
{
    libcocoa_ref pool = libcocoa_pool_create();
    CHECK(NSApplication_sharedApplication());
    libcocoa_ref first = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 240, 120, "First");
    libcocoa_ref second = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 240, 120, "Second");
    CHECK(first && second);
    CHECK(!libcocoa_window_set_shadow(NULL, true));
    BOOL (*get_shadow)(id, SEL) = (BOOL (*)(id, SEL))objc_msgSend;
    SEL has_shadow = sel_registerName("hasShadow");
    CHECK(libcocoa_window_set_shadow(first, false));
    CHECK(!get_shadow((id)first, has_shadow));
    CHECK(libcocoa_window_set_shadow(first, true));
    CHECK(get_shadow((id)first, has_shadow));
    SEL get_background = sel_registerName("backgroundColor");
    id (*get_object)(id, SEL) = (id (*)(id, SEL))objc_msgSend;
    id default_background = get_object((id)first, get_background);
    libcocoa_rgba background = {0.34, 0.60, 0.65, 1};
    CHECK(libcocoa_window_set_background_color(first, &background));
    id tint = get_object((id)first, get_background);
    CHECK(tint && !((BOOL (*)(id, SEL, id))objc_msgSend)(tint, sel_registerName("isEqual:"), default_background));
    background.red = NAN;
    CHECK(!libcocoa_window_set_background_color(first, &background));
    CHECK(get_object((id)first, get_background) == tint);
    CHECK(libcocoa_window_set_background_color(first, NULL));
    id restored = get_object((id)first, get_background);
    CHECK(((BOOL (*)(id, SEL, id))objc_msgSend)(restored, sel_registerName("isEqual:"), default_background));
    char window_title[] = "連絡先";
    CHECK(libcocoa_window_set_title(first, window_title));
    memset(window_title, 'x', sizeof(window_title) - 1);
    CHECK(!libcocoa_window_set_title(first, "\xff"));
    id title = ((id (*)(id, SEL))objc_msgSend)((id)first, sel_registerName("title"));
    CHECK(title && strcmp(NSString_UTF8String(title), "連絡先") == 0);
    SEL visibility = sel_registerName("titleVisibility");
    long (*get_visibility)(id, SEL) = (long (*)(id, SEL))objc_msgSend;
    if (class_getInstanceMethod(object_getClass((id)first), visibility)) {
        CHECK(libcocoa_window_set_title_visible(first, false));
        CHECK(get_visibility((id)first, visibility) == 1);
        CHECK(get_object((id)first, sel_registerName("title")) == title);
        CHECK(libcocoa_window_set_title_visible(first, true));
        CHECK(get_visibility((id)first, visibility) == 0);
    } else {
        CHECK(!libcocoa_window_set_title_visible(first, false));
    }
    libcocoa_ref entry = libcocoa_control_entry("Email", 120);
    CHECK(entry && !libcocoa_window_set_initial_focus(first, entry));
    libcocoa_view_attach(entry, libcocoa_window_content(first));
    CHECK(!libcocoa_window_set_initial_focus(second, entry));
    CHECK(libcocoa_window_set_initial_focus(first, entry));
    SEL initial = sel_registerName("initialFirstResponder");
    CHECK(((id (*)(id, SEL))objc_msgSend)((id)first, initial) == (id)entry);
    CHECK(libcocoa_window_set_initial_focus(first, NULL));
    CHECK(!((id (*)(id, SEL))objc_msgSend)((id)first, initial));
    libcocoa_view_detach(entry);
    libcocoa_release(entry);
    libcocoa_ref button = libcocoa_control_button("Default", libcocoa_application_terminate, NULL);
    CHECK(button);
    libcocoa_view_attach(button, libcocoa_window_content(first));
    CHECK(!libcocoa_window_set_default_button(second, button));
    CHECK(libcocoa_window_set_default_button(first, button));
    SEL get_default = sel_registerName("defaultButtonCell");
    CHECK(((id (*)(id, SEL))objc_msgSend)((id)first, get_default));
    CHECK(libcocoa_window_set_default_button(first, NULL));
    CHECK(!((id (*)(id, SEL))objc_msgSend)((id)first, get_default));
    libcocoa_view_detach(button);
    libcocoa_release(button);
    SEL ratio = sel_registerName("contentAspectRatio");
    CGSize (*get_size)(id, SEL) = (CGSize (*)(id, SEL))objc_msgSend;
    CHECK(!libcocoa_window_set_content_aspect_ratio(NULL, 4, 3));
    CHECK(libcocoa_window_set_content_aspect_ratio(first, 4, 3));
    CHECK(CGSizeEqualToSize(get_size((id)first, ratio), CGSizeMake(4, 3)));
    CHECK(!libcocoa_window_set_content_aspect_ratio(first, NAN, 3));
    CHECK(!libcocoa_window_set_content_aspect_ratio(first, 4, 0));
    CHECK(CGSizeEqualToSize(get_size((id)first, ratio), CGSizeMake(4, 3)));
    CHECK(libcocoa_window_set_content_aspect_ratio(first, 0, 0));
    CHECK(CGSizeEqualToSize(get_size((id)first, ratio), CGSizeZero));
    SEL get_steps = sel_registerName("contentResizeIncrements");
    CHECK(libcocoa_window_set_content_resize_increments(first, 16, 8));
    CHECK(!libcocoa_window_set_content_resize_increments(first, 0, 8));
    CHECK(!libcocoa_window_set_content_resize_increments(first, 16, INFINITY));
    CHECK(CGSizeEqualToSize(get_size((id)first, get_steps), CGSizeMake(16, 8)));
    CHECK(libcocoa_window_set_content_resize_increments(first, 1, 1));
    CHECK(CGSizeEqualToSize(get_size((id)first, get_steps), CGSizeMake(1, 1)));
    SEL max_size = sel_registerName("contentMaxSize");
    CGSize defaults = get_size((id)first, max_size);
    libcocoa_window_minimum(first, 220, 100);
    CHECK(libcocoa_window_set_content_maximum(first, 320, 200));
    CHECK(!libcocoa_window_set_content_maximum(first, 210, 200));
    CHECK(!libcocoa_window_set_content_maximum(first, 320, INFINITY));
    CHECK(CGSizeEqualToSize(get_size((id)first, max_size), CGSizeMake(320, 200)));
    CHECK(libcocoa_window_size_within_limits(first, 500, 50));
    libcocoa_window_metrics metrics = libcocoa_window_get_metrics(first);
    CHECK(metrics.width == 320 && metrics.height == 100);
    CHECK(libcocoa_window_set_content_maximum(first, 0, 200));
    CHECK(CGSizeEqualToSize(get_size((id)first, max_size), CGSizeMake(defaults.width, 200)));
    CHECK(libcocoa_window_set_content_maximum(first, 0, 0));
    CHECK(CGSizeEqualToSize(get_size((id)first, max_size), defaults));
    CHECK(libcocoa_window_size_within_limits(first, 400, 170));
    CHECK(libcocoa_window_get_metrics(first).width == 400);
    CHECK(!libcocoa_window_zoomed(NULL));
    CHECK(!libcocoa_window_set_zoomed(NULL, true));
    CHECK(!libcocoa_window_set_zoomed(first, true));
    libcocoa_ref fixed = libcocoa_window_create(LIBCOCOA_WINDOW_BORDERLESS_PALETTE, 240, 120, "Fixed");
    CHECK(fixed);
    libcocoa_window_focus(fixed);
    CHECK(!libcocoa_window_set_zoomed(fixed, true));
    libcocoa_window_close(fixed);
    libcocoa_release(fixed);
    char name[64];
    snprintf(name, sizeof(name), "libcocoa-frame-test-%ld", (long)getpid());
    CHECK(!libcocoa_window_set_frame_autosave_name(NULL, name));
    CHECK(libcocoa_window_set_frame_autosave_name(first, name));
    CHECK(!libcocoa_window_set_frame_autosave_name(first, "\xff"));
    const char *actual = autosave_name(first);
    CHECK(actual && strcmp(actual, name) == 0);
    CHECK(!libcocoa_window_set_frame_autosave_name(second, name));
    CHECK(libcocoa_window_set_frame_autosave_name(first, NULL));
    CHECK(libcocoa_window_set_frame_autosave_name(second, name));
    CHECK(libcocoa_window_set_frame_autosave_name(second, ""));
    libcocoa_release(second);
    libcocoa_release(first);
    libcocoa_pool_drain(pool);
    return EXIT_SUCCESS;
}
