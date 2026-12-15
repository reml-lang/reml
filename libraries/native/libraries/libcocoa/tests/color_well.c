#include <libcocoa/color_well.h>
#include <libcocoa/libcocoa.h>

#include <math.h>
#include <stdio.h>
#include <stdlib.h>

#define CHECK(condition) do { \
    if (!(condition)) { \
        fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #condition); \
        return EXIT_FAILURE; \
    } \
} while (0)

static void count_action(void *context)
{
    ++*(unsigned *)context;
}

int main(void)
{
    libcocoa_ref pool = libcocoa_pool_create();
    CHECK(NSApplication_sharedApplication());
    CHECK(!libcocoa_color_well_create((libcocoa_rgba){NAN, 0, 0, 1}));
    libcocoa_ref well = libcocoa_color_well_create((libcocoa_rgba){0.125, 0.375, 0.75, 0.5});
    CHECK(well);
    CHECK(!libcocoa_color_well_set_supports_alpha(NULL, true));
    SEL alpha_support = sel_registerName("supportsAlpha");
    if (class_getInstanceMethod(object_getClass((id)well), alpha_support)) {
        BOOL (*get_flag)(id, SEL) = (BOOL (*)(id, SEL))objc_msgSend;
        CHECK(libcocoa_color_well_set_supports_alpha(well, false));
        CHECK(!get_flag((id)well, alpha_support));
        CHECK(libcocoa_color_well_set_supports_alpha(well, true));
        Class color_class = ObjC_getClass("NSColor");
        if (!get_flag((id)color_class, sel_registerName("ignoresAlpha"))) CHECK(get_flag((id)well, alpha_support));
    } else {
        CHECK(!libcocoa_color_well_set_supports_alpha(well, true));
    }
    libcocoa_rgba color;
    CHECK(!libcocoa_color_well_get_rgba(well, NULL));
    CHECK(!libcocoa_color_well_set_rgba(well, (libcocoa_rgba){0, 0, 0, 1.5}));
    CHECK(libcocoa_color_well_get_rgba(well, &color));
    CHECK(fabs(color.red - 0.125) < 0.001 && fabs(color.green - 0.375) < 0.001 &&
        fabs(color.blue - 0.75) < 0.001 && fabs(color.alpha - 0.5) < 0.001);

    unsigned calls = 0;
    CHECK(!libcocoa_color_well_set_callback(NULL, count_action, &calls));
    CHECK(libcocoa_color_well_set_callback(well, count_action, &calls));
    CHECK(libcocoa_color_well_set_rgba(well, (libcocoa_rgba){1, 0, 0.5, 0.25}) && calls == 0);
    id target = ((id (*)(id, SEL))objc_msgSend)((id)well, sel_registerName("target"));
    SEL get_action = sel_registerName("action");
    SEL action = ((SEL (*)(id, SEL))objc_msgSend)((id)well, get_action);
    CHECK(target && action);
    ((void (*)(id, SEL, id))objc_msgSend)(target, action, (id)well);
    CHECK(calls == 1);
    CHECK(libcocoa_color_well_set_callback(well, NULL, NULL));
    CHECK(!((SEL (*)(id, SEL))objc_msgSend)((id)well, get_action));
    CHECK(libcocoa_color_well_get_rgba(well, &color));
    CHECK(fabs(color.red - 1) < 0.001 && fabs(color.alpha - 0.25) < 0.001);
    id gray = ((id (*)(Class, SEL, CGFloat, CGFloat))objc_msgSend)(
        ObjC_getClass("NSColor"), ObjC_selRegisterName("colorWithGenericGamma22White:alpha:"), 0.5, 0.6);
    ((void (*)(id, SEL, id))objc_msgSend)((id)well, ObjC_selRegisterName("setColor:"), gray);
    CHECK(libcocoa_color_well_get_rgba(well, &color));
    CHECK(fabs(color.red - color.green) < 0.001 && fabs(color.red - color.blue) < 0.001 &&
        fabs(color.alpha - 0.6) < 0.001);
    libcocoa_release(well);
    libcocoa_pool_drain(pool);
    return EXIT_SUCCESS;
}
