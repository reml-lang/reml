#include <libcocoa/libcocoa.h>
#include <libcocoa/slider.h>

#include <float.h>
#include <math.h>
#include <stdint.h>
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
    CHECK(!libcocoa_slider_create(1, 1, 1));
    CHECK(!libcocoa_slider_create(2, 1, 1));
    CHECK(!libcocoa_slider_create(0, 1, -1));
    CHECK(!libcocoa_slider_create(0, INFINITY, 0));
    CHECK(!libcocoa_slider_create(-DBL_MAX, DBL_MAX, 0));
    CHECK(isnan(libcocoa_slider_value(NULL)));
    CHECK(!libcocoa_slider_set_value(NULL, 0));

    libcocoa_ref slider = libcocoa_slider_create(-20, -5, -12.5);
    CHECK(slider);
    const libcocoa_rgba teal = {0.08, 0.55, 0.48, 1};
    const libcocoa_rgba invalid_color = {2, 0, 0, 1};
    CHECK(!libcocoa_slider_set_track_fill_color(NULL, &teal));
    SEL fill = sel_registerName("trackFillColor");
    if (class_getInstanceMethod(object_getClass((id)slider), fill)) {
        CHECK(libcocoa_slider_set_track_fill_color(slider, &teal));
        id color = ((id (*)(id, SEL))objc_msgSend)((id)slider, fill);
        CHECK(color && !libcocoa_slider_set_track_fill_color(slider, &invalid_color));
        CHECK(((id (*)(id, SEL))objc_msgSend)((id)slider, fill) == color);
        CHECK(libcocoa_slider_set_track_fill_color(slider, NULL));
        CHECK(!((id (*)(id, SEL))objc_msgSend)((id)slider, fill));
    } else {
        CHECK(!libcocoa_slider_set_track_fill_color(slider, &teal));
    }
    SEL vertical = sel_registerName("isVertical");
    BOOL (*get_flag)(id, SEL) = (BOOL (*)(id, SEL))objc_msgSend;
    CHECK(!libcocoa_slider_set_vertical(NULL, true));
    CHECK(libcocoa_slider_set_vertical(slider, true) && get_flag((id)slider, vertical));
    CHECK(libcocoa_slider_set_vertical(slider, false) && !get_flag((id)slider, vertical));
    CHECK(libcocoa_slider_value(slider) == -12.5);
    CHECK(!libcocoa_slider_set_value(slider, -4));
    CHECK(!libcocoa_slider_set_value(slider, -21));
    CHECK(!libcocoa_slider_set_value(slider, NAN));
    CHECK(libcocoa_slider_value(slider) == -12.5);
    CHECK(libcocoa_slider_set_value(slider, -20));
    CHECK(libcocoa_slider_value(slider) == -20);
    CHECK(libcocoa_slider_set_value(slider, -5));
    CHECK(libcocoa_slider_value(slider) == -5);
    SEL count = sel_registerName("numberOfTickMarks");
    SEL snaps = sel_registerName("allowsTickMarkValuesOnly");
    CHECK(!libcocoa_slider_set_ticks(NULL, 5, true));
    CHECK(libcocoa_slider_set_ticks(slider, 4, true));
    CHECK(((NSInteger (*)(id, SEL))objc_msgSend)((id)slider, count) == 4);
    CHECK(((BOOL (*)(id, SEL))objc_msgSend)((id)slider, snaps));
    CHECK(!libcocoa_slider_set_tick_position(NULL, LIBCOCOA_SLIDER_TICKS_ABOVE_OR_LEADING));
    CHECK(libcocoa_slider_set_tick_position(slider, LIBCOCOA_SLIDER_TICKS_ABOVE_OR_LEADING));
    CHECK(!libcocoa_slider_set_tick_position(slider, (libcocoa_slider_tick_position)99));
    CHECK(((NSUInteger (*)(id, SEL))objc_msgSend)((id)slider, sel_registerName("tickMarkPosition")) == 1);
    CHECK(libcocoa_slider_value(slider) == -5);
    double values[] = {999, 999, 999};
    CHECK(libcocoa_slider_tick_values(NULL, values, 3) == 0 && values[0] == 999);
    CHECK(libcocoa_slider_tick_values(slider, NULL, 0) == 4);
    CHECK(libcocoa_slider_tick_values(slider, values, 2) == 4);
    CHECK(values[0] == -20 && values[1] == -15 && values[2] == 999);
    CHECK(!libcocoa_slider_set_ticks(slider, 1, false));
    CHECK(!libcocoa_slider_set_ticks(slider, SIZE_MAX, false));
    CHECK(((NSInteger (*)(id, SEL))objc_msgSend)((id)slider, count) == 4);
    CHECK(libcocoa_slider_set_ticks(slider, 4, false));
    CHECK(!((BOOL (*)(id, SEL))objc_msgSend)((id)slider, snaps));
    unsigned calls = 0;
    CHECK(libcocoa_slider_set_callback(slider, true, count_action, &calls));
    id native = (id)slider;
    SEL continuous = sel_registerName("isContinuous");
    CHECK(((BOOL (*)(id, SEL))objc_msgSend)(native, continuous));
    CHECK(libcocoa_slider_set_value(slider, -10) && calls == 0);
    CHECK(libcocoa_slider_set_callback(slider, false, count_action, &calls));
    CHECK(!((BOOL (*)(id, SEL))objc_msgSend)(native, continuous));
    id target = ((id (*)(id, SEL))objc_msgSend)(native, sel_registerName("target"));
    SEL get_action = sel_registerName("action");
    SEL action = ((SEL (*)(id, SEL))objc_msgSend)(native, get_action);
    CHECK(target && action);
    ((void (*)(id, SEL, id))objc_msgSend)(target, action, native);
    CHECK(calls == 1);
    CHECK(libcocoa_slider_set_callback(slider, false, NULL, NULL));
    CHECK(!((SEL (*)(id, SEL))objc_msgSend)(native, get_action));
    CHECK(libcocoa_slider_set_ticks(slider, 0, true));
    CHECK(libcocoa_slider_tick_values(slider, values, 3) == 0 && values[2] == 999);
    CHECK(((NSInteger (*)(id, SEL))objc_msgSend)((id)slider, count) == 0);
    CHECK(!((BOOL (*)(id, SEL))objc_msgSend)((id)slider, snaps));
    CHECK(!libcocoa_slider_set_range(NULL, 0, 100));
    CHECK(!libcocoa_slider_set_range(slider, 20, 10));
    CHECK(!libcocoa_slider_set_range(slider, -DBL_MAX, DBL_MAX));
    CHECK(libcocoa_slider_value(slider) == -10);
    CHECK(libcocoa_slider_set_callback(slider, false, count_action, &calls));
    CHECK(libcocoa_slider_set_range(slider, 25, 50) && libcocoa_slider_value(slider) == 25);
    CHECK(libcocoa_slider_set_range(slider, 0, 10) && libcocoa_slider_value(slider) == 10);
    CHECK(libcocoa_slider_set_range(slider, 0, 20) && libcocoa_slider_value(slider) == 10);
    CHECK(calls == 1);
    CHECK(libcocoa_slider_set_callback(slider, false, NULL, NULL));
    libcocoa_release(slider);
    libcocoa_pool_drain(pool);
    return EXIT_SUCCESS;
}
