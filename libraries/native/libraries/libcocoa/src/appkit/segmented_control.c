#include "libcocoa/segmented_control.h"
#include "libcocoa/common/types.h"
#include "control_action.h"
#include "color_internal.h"

#include <math.h>

enum { SelectOne = 0, Momentary = 2, MaximumSegments = 2049 };

static bool is_segmented_control(libcocoa_ref control)
{
    return ((BOOL (*)(id, SEL, Class))objc_msgSend)(
        (id)control, sel_registerName("isKindOfClass:"), objc_getClass("NSSegmentedControl"));
}

static bool has_segment(libcocoa_ref control, size_t index)
{
    if (!is_segmented_control(control)) return false;
    NSInteger count = ((NSInteger (*)(id, SEL))objc_msgSend)((id)control, sel_registerName("segmentCount"));
    return index < (size_t)count;
}

libcocoa_ref libcocoa_segmented_control_create(const char *const *labels, size_t count)
{
    if (!labels || !count || count > MaximumSegments) {
        return NULL;
    }
    Class cls = objc_getClass("NSSegmentedControl");
    SEL create = sel_registerName("segmentedControlWithLabels:trackingMode:target:action:");
    if (!class_getClassMethod(cls, create)) {
        return NULL;
    }
    id texts = ((id (*)(Class, SEL, NSUInteger))objc_msgSend)(
        objc_getClass("NSMutableArray"), sel_registerName("arrayWithCapacity:"), count);
    for (size_t index = 0; index < count; ++index) {
        libcocoa_ref text = labels[index] ? libcocoa_string_from_utf8(labels[index]) : NULL;
        if (!text) {
            return NULL;
        }
        ((void (*)(id, SEL, id))objc_msgSend)(texts, sel_registerName("addObject:"), (id)text);
    }
    id control = ((id (*)(Class, SEL, id, NSUInteger, id, SEL))objc_msgSend)(
        cls, create, texts, SelectOne, nil, NULL);
    ((void (*)(id, SEL, NSInteger))objc_msgSend)(control, sel_registerName("setSelectedSegment:"), 0);
    return libcocoa_retain((libcocoa_ref)control);
}

long libcocoa_segmented_control_selection(libcocoa_ref control)
{
    return is_segmented_control(control)
        ? ((NSInteger (*)(id, SEL))objc_msgSend)((id)control, sel_registerName("selectedSegment")) : -1;
}

bool libcocoa_segmented_control_select(libcocoa_ref control, size_t index)
{
    if (!has_segment(control, index)) {
        return false;
    }
    ((void (*)(id, SEL, NSInteger))objc_msgSend)((id)control, sel_registerName("setSelectedSegment:"), index);
    return true;
}

bool libcocoa_segmented_control_set_momentary(libcocoa_ref control, bool momentary)
{
    SEL set = sel_registerName("setTrackingMode:");
    if (!is_segmented_control(control) || !class_getInstanceMethod(object_getClass((id)control), set)) {
        return false;
    }
    id native = (id)control;
    ((void (*)(id, SEL, NSUInteger))objc_msgSend)(native, set, momentary ? Momentary : SelectOne);
    return true;
}

bool libcocoa_segmented_control_set_label(libcocoa_ref control, size_t index, const char *label)
{
    if (!label || !has_segment(control, index)) return false;
    libcocoa_ref text = libcocoa_string_from_utf8(label);
    if (!text) return false;
    id native = (id)control;
    ((void (*)(id, SEL, id, NSInteger))objc_msgSend)(native, sel_registerName("setLabel:forSegment:"),
        (id)text, (NSInteger)index);
    ((void (*)(id, SEL))objc_msgSend)(native, sel_registerName("invalidateIntrinsicContentSize"));
    return true;
}

bool libcocoa_segmented_control_set_width(libcocoa_ref control, size_t index, double width)
{
    if (!isfinite(width) || width < 0 || !has_segment(control, index)) return false;
    id native = (id)control;
    ((void (*)(id, SEL, CGFloat, NSInteger))objc_msgSend)(native, sel_registerName("setWidth:forSegment:"),
        width, (NSInteger)index);
    ((void (*)(id, SEL))objc_msgSend)(native, sel_registerName("invalidateIntrinsicContentSize"));
    return true;
}

bool libcocoa_segmented_control_set_enabled(libcocoa_ref control, size_t index, bool enabled)
{
    if (!has_segment(control, index)) return false;
    ((void (*)(id, SEL, BOOL, NSInteger))objc_msgSend)((id)control, sel_registerName("setEnabled:forSegment:"),
        enabled, (NSInteger)index);
    return true;
}

bool libcocoa_segmented_control_set_callback(libcocoa_ref control, libcocoa_callback callback, void *context)
{
    return is_segmented_control(control) && libcocoa_control_bind_action(control, callback, context);
}

bool libcocoa_segmented_control_set_tooltip(libcocoa_ref control, size_t index, const char *tooltip)
{
    SEL setter = sel_registerName("setToolTip:forSegment:");
    if (!has_segment(control, index) || !class_getInstanceMethod(objc_getClass("NSSegmentedControl"), setter)) {
        return false;
    }
    libcocoa_ref text = tooltip ? libcocoa_string_from_utf8(tooltip) : NULL;
    if (tooltip && !text) return false;
    ((void (*)(id, SEL, id, NSInteger))objc_msgSend)((id)control, setter, (id)text, (NSInteger)index);
    return true;
}

bool libcocoa_segmented_control_set_distribution(libcocoa_ref control, libcocoa_segment_distribution distribution)
{
    if (distribution < LIBCOCOA_SEGMENT_DISTRIBUTION_FIT || distribution > LIBCOCOA_SEGMENT_DISTRIBUTION_PROPORTIONAL) {
        return false;
    }
    SEL set = sel_registerName("setSegmentDistribution:");
    if (!is_segmented_control(control) || !class_getInstanceMethod(object_getClass((id)control), set)) {
        return false;
    }
    /* The libcocoa values match NSSegmentDistribution. */
    ((void (*)(id, SEL, NSInteger))objc_msgSend)((id)control, set, (NSInteger)distribution);
    ((void (*)(id, SEL))objc_msgSend)((id)control, sel_registerName("invalidateIntrinsicContentSize"));
    return true;
}

bool libcocoa_segmented_control_set_style(libcocoa_ref control, libcocoa_segment_style style)
{
    if (style != LIBCOCOA_SEGMENT_STYLE_AUTOMATIC && style != LIBCOCOA_SEGMENT_STYLE_ROUNDED &&
        style != LIBCOCOA_SEGMENT_STYLE_ROUND_RECT && style != LIBCOCOA_SEGMENT_STYLE_TEXTURED_SQUARE &&
        style != LIBCOCOA_SEGMENT_STYLE_SMALL_SQUARE && style != LIBCOCOA_SEGMENT_STYLE_SEPARATED) {
        return false;
    }
    SEL set = sel_registerName("setSegmentStyle:");
    if (!is_segmented_control(control) || !class_getInstanceMethod(object_getClass((id)control), set)) {
        return false;
    }
    /* The libcocoa values match NSSegmentStyle. */
    ((void (*)(id, SEL, NSInteger))objc_msgSend)((id)control, set, (NSInteger)style);
    ((void (*)(id, SEL))objc_msgSend)((id)control, sel_registerName("invalidateIntrinsicContentSize"));
    return true;
}

bool libcocoa_segmented_control_set_selected_color(libcocoa_ref control, const libcocoa_rgba *color)
{
    SEL set = sel_registerName("setSelectedSegmentBezelColor:");
    if (!is_segmented_control(control) || !class_getInstanceMethod(object_getClass((id)control), set)) {
        return false;
    }
    id native_color = color ? libcocoa_color_make_srgb(*color) : nil;
    if (color && !native_color) {
        return false;
    }
    ((void (*)(id, SEL, id))objc_msgSend)((id)control, set, native_color);
    return true;
}

bool libcocoa_segmented_control_set_menu(libcocoa_ref control, size_t index, libcocoa_ref menu)
{
    if (!has_segment(control, index) || (menu && !((BOOL (*)(id, SEL, Class))objc_msgSend)(
        (id)menu, sel_registerName("isKindOfClass:"), objc_getClass("NSMenu")))) {
        return false;
    }
    ((void (*)(id, SEL, id, NSInteger))objc_msgSend)((id)control, sel_registerName("setMenu:forSegment:"),
        (id)menu, (NSInteger)index);
    return true;
}

bool libcocoa_segmented_control_set_menu_indicator(libcocoa_ref control, size_t index, bool shown)
{
    SEL set = sel_registerName("setShowsMenuIndicator:forSegment:");
    if (!has_segment(control, index) || !class_getInstanceMethod(object_getClass((id)control), set)) {
        return false;
    }
    ((void (*)(id, SEL, BOOL, NSInteger))objc_msgSend)((id)control, set, shown, (NSInteger)index);
    ((void (*)(id, SEL))objc_msgSend)((id)control, sel_registerName("invalidateIntrinsicContentSize"));
    return true;
}
