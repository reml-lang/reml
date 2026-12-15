#include <libcocoa/context_menu.h>
#include <libcocoa/libcocoa.h>
#include <libcocoa/segmented_control.h>

#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(condition) do { \
    if (!(condition)) { \
        fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #condition); \
        return EXIT_FAILURE; \
    } \
} while (0)

static void update(void *context)
{
    ++*(unsigned *)context;
}

int main(void)
{
    libcocoa_ref pool = libcocoa_pool_create();
    CHECK(NSApplication_sharedApplication());
    CHECK(!libcocoa_segmented_control_create(NULL, 1));
    const char *invalid[] = {"\xff"};
    CHECK(!libcocoa_segmented_control_create(invalid, 1));
    char first[] = "cm";
    const char *labels[] = {first, "インチ"};
    libcocoa_ref temporary = libcocoa_pool_create();
    libcocoa_ref control = libcocoa_segmented_control_create(labels, 2);
    libcocoa_pool_drain(temporary);
    first[0] = 'm';
    CHECK(control && libcocoa_segmented_control_selection(control) == 0);
    id native = (id)control;
    id text = ((id (*)(id, SEL, NSInteger))objc_msgSend)(native, sel_registerName("labelForSegment:"), 0);
    CHECK(text && strcmp(NSString_UTF8String(text), "cm") == 0);
    unsigned calls = 0;
    CHECK(libcocoa_segmented_control_set_callback(control, update, &calls));
    SEL enabled = sel_registerName("isEnabledForSegment:");
    CHECK(!libcocoa_segmented_control_set_enabled(control, 2, false));
    CHECK(libcocoa_segmented_control_set_enabled(control, 1, false));
    CHECK(!((BOOL (*)(id, SEL, NSInteger))objc_msgSend)(native, enabled, 1));
    CHECK(((BOOL (*)(id, SEL, NSInteger))objc_msgSend)(native, enabled, 0) && calls == 0);
    CHECK(libcocoa_segmented_control_set_enabled(control, 1, true));
    CHECK(libcocoa_segmented_control_select(control, 1));
    CHECK(!libcocoa_segmented_control_select(control, 2));
    CHECK(libcocoa_segmented_control_selection(control) == 1 && calls == 0);
    char long_label[] = "センチメートル";
    CHECK(libcocoa_segmented_control_set_label(control, 0, long_label));
    memset(long_label, 'x', sizeof(long_label) - 1);
    CHECK(!libcocoa_segmented_control_set_label(control, 0, "\xff"));
    CHECK(!libcocoa_segmented_control_set_label(control, 2, "Outside"));
    id copied = ((id (*)(id, SEL, NSInteger))objc_msgSend)(native, sel_registerName("labelForSegment:"), 0);
    CHECK(copied && strcmp(NSString_UTF8String(copied), "センチメートル") == 0);
    CHECK(libcocoa_segmented_control_selection(control) == 1 && calls == 0);
    SEL get_width = sel_registerName("widthForSegment:");
    CGFloat (*width)(id, SEL, NSInteger) = (CGFloat (*)(id, SEL, NSInteger))objc_msgSend;
    CHECK(libcocoa_segmented_control_set_width(control, 0, 90.5));
    CHECK(!libcocoa_segmented_control_set_width(control, 0, -1));
    CHECK(!libcocoa_segmented_control_set_width(control, 0, INFINITY));
    CHECK(!libcocoa_segmented_control_set_width(control, 2, 35));
    CHECK(width(native, get_width, 0) == 90.5);
    CHECK(libcocoa_segmented_control_set_width(control, 0, 0));
    CHECK(width(native, get_width, 0) == 0 && calls == 0);
    SEL tracking = sel_registerName("trackingMode");
    NSUInteger (*get_mode)(id, SEL) = (NSUInteger (*)(id, SEL))objc_msgSend;
    CHECK(!libcocoa_segmented_control_set_momentary(NULL, true));
    CHECK(libcocoa_segmented_control_set_momentary(control, true));
    CHECK(get_mode(native, tracking) == 2);
    CHECK(libcocoa_segmented_control_set_momentary(control, false));
    CHECK(get_mode(native, tracking) == 0 && calls == 0);
    CHECK(libcocoa_segmented_control_set_callback(control, NULL, NULL));
    CHECK(!((SEL (*)(id, SEL))objc_msgSend)(native, sel_registerName("action")));
    SEL tooltip = sel_registerName("toolTipForSegment:");
    if (class_getInstanceMethod(objc_getClass("NSSegmentedControl"), tooltip)) {
        char tip[] = "インチ";
        CHECK(libcocoa_segmented_control_set_tooltip(control, 1, tip));
        memset(tip, 'x', sizeof(tip) - 1);
        CHECK(!libcocoa_segmented_control_set_tooltip(control, 1, "\xff"));
        CHECK(!libcocoa_segmented_control_set_tooltip(control, 2, "Outside"));
        id value = ((id (*)(id, SEL, NSInteger))objc_msgSend)(native, tooltip, 1);
        CHECK(value && strcmp(NSString_UTF8String(value), "インチ") == 0);
        CHECK(libcocoa_segmented_control_set_tooltip(control, 1, NULL));
        CHECK(!((id (*)(id, SEL, NSInteger))objc_msgSend)(native, tooltip, 1));
    }
    SEL get_distribution = sel_registerName("segmentDistribution");
    CHECK(!libcocoa_segmented_control_set_distribution(NULL, LIBCOCOA_SEGMENT_DISTRIBUTION_EQUAL));
    if (class_getInstanceMethod(objc_getClass("NSSegmentedControl"), get_distribution)) {
        CHECK(libcocoa_segmented_control_set_distribution(control, LIBCOCOA_SEGMENT_DISTRIBUTION_EQUAL));
        CHECK(!libcocoa_segmented_control_set_distribution(control, (libcocoa_segment_distribution)99));
        CHECK(get_mode(native, get_distribution) == LIBCOCOA_SEGMENT_DISTRIBUTION_EQUAL);
        CHECK(libcocoa_segmented_control_set_distribution(control, LIBCOCOA_SEGMENT_DISTRIBUTION_FILL));
        CHECK(get_mode(native, get_distribution) == LIBCOCOA_SEGMENT_DISTRIBUTION_FILL);
    }
    SEL get_style = sel_registerName("segmentStyle");
    CHECK(!libcocoa_segmented_control_set_style(NULL, LIBCOCOA_SEGMENT_STYLE_SEPARATED));
    if (class_getInstanceMethod(objc_getClass("NSSegmentedControl"), get_style)) {
        CHECK(libcocoa_segmented_control_set_style(control, LIBCOCOA_SEGMENT_STYLE_SEPARATED));
        CHECK(!libcocoa_segmented_control_set_style(control, (libcocoa_segment_style)99));
        CHECK(get_mode(native, get_style) == LIBCOCOA_SEGMENT_STYLE_SEPARATED);
        CHECK(libcocoa_segmented_control_set_style(control, LIBCOCOA_SEGMENT_STYLE_AUTOMATIC));
        CHECK(get_mode(native, get_style) == LIBCOCOA_SEGMENT_STYLE_AUTOMATIC);
    }
    const libcocoa_rgba tint = {0.2, 0.4, 0.5, 1};
    const libcocoa_rgba invalid_tint = {0, NAN, 0, 1};
    SEL color = sel_registerName("selectedSegmentBezelColor");
    id (*color_at)(id, SEL) = (id (*)(id, SEL))objc_msgSend;
    if (class_getInstanceMethod(objc_getClass("NSSegmentedControl"), color)) {
        CHECK(libcocoa_segmented_control_set_selected_color(control, &tint));
        CHECK(!libcocoa_segmented_control_set_selected_color(control, &invalid_tint));
        CHECK(color_at(native, color));
        CHECK(libcocoa_segmented_control_set_selected_color(control, NULL));
        CHECK(!color_at(native, color));
    }
    const libcocoa_context_menu_item items[] = {{"Update", update, &calls}};
    libcocoa_ref menu = libcocoa_context_menu_create(items, 1);
    id (*segment_menu)(id, SEL, NSInteger) = (id (*)(id, SEL, NSInteger))objc_msgSend;
    SEL menu_selector = sel_registerName("menuForSegment:");
    CHECK(menu && !libcocoa_segmented_control_set_menu(control, 2, menu));
    CHECK(!libcocoa_segmented_control_set_menu(control, 0, (libcocoa_ref)copied));
    CHECK(libcocoa_segmented_control_set_menu(control, 0, menu));
    libcocoa_release(menu);
    CHECK(segment_menu(native, menu_selector, 0) == (id)menu);
    ((void (*)(id, SEL, NSInteger))objc_msgSend)((id)menu, sel_registerName("performActionForItemAtIndex:"), 0);
    CHECK(calls == 1);
    CHECK(libcocoa_segmented_control_set_menu(control, 0, NULL));
    CHECK(!segment_menu(native, menu_selector, 0));
    SEL indicator = sel_registerName("showsMenuIndicatorForSegment:");
    BOOL (*shown)(id, SEL, NSInteger) = (BOOL (*)(id, SEL, NSInteger))objc_msgSend;
    if (class_getInstanceMethod(objc_getClass("NSSegmentedControl"), indicator)) {
        CHECK(!libcocoa_segmented_control_set_menu_indicator(control, 2, true));
        CHECK(libcocoa_segmented_control_set_menu_indicator(control, 0, true));
        CHECK(shown(native, indicator, 0));
        CHECK(libcocoa_segmented_control_set_menu_indicator(control, 0, false));
        CHECK(!shown(native, indicator, 0));
    }
    libcocoa_release(control);
    libcocoa_pool_drain(pool);
    return EXIT_SUCCESS;
}
