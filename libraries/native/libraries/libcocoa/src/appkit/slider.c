#include "libcocoa/slider.h"
#include "libcocoa/appkit/view.h"
#include "control_action.h"
#include "color_internal.h"

#include <limits.h>
#include <math.h>

static double get_value(id slider, const char *selector)
{
    return ((double (*)(id, SEL))objc_msgSend)(slider, sel_registerName(selector));
}

static void set_value(id slider, const char *selector, double value)
{
    ((void (*)(id, SEL, double))objc_msgSend)(slider, sel_registerName(selector), value);
}

static bool valid_range(double minimum, double maximum)
{
    return isfinite(minimum) && isfinite(maximum) && minimum < maximum && isfinite(maximum - minimum);
}

static bool is_slider(libcocoa_ref slider)
{
    return ((BOOL (*)(id, SEL, Class))objc_msgSend)(
        (id)slider, sel_registerName("isKindOfClass:"), objc_getClass("NSSlider"));
}

libcocoa_ref libcocoa_slider_create(double minimum, double maximum, double value)
{
    if (!valid_range(minimum, maximum) || !isfinite(value) || value < minimum || value > maximum) {
        return NULL;
    }

    Class cls = objc_getClass("NSSlider");
    SEL create = sel_registerName("sliderWithValue:minValue:maxValue:target:action:");
    if (!class_getClassMethod(cls, create)) {
        return NULL;
    }
    id slider = ((id (*)(Class, SEL, double, double, double, id, SEL))objc_msgSend)(
        cls, create, value, minimum, maximum, nil, NULL);
    ((void (*)(id, SEL, BOOL))objc_msgSend)(slider, sel_registerName("setVertical:"), NO);
    NSView_setFrame(slider, CGRectMake(0, 0, 160, 24));
    return libcocoa_retain((libcocoa_ref)slider);
}

double libcocoa_slider_value(libcocoa_ref slider)
{
    return slider ? get_value((id)slider, "doubleValue") : NAN;
}

bool libcocoa_slider_set_value(libcocoa_ref slider, double value)
{
    if (!slider || !isfinite(value) || value < get_value((id)slider, "minValue") ||
        value > get_value((id)slider, "maxValue")) {
        return false;
    }
    set_value((id)slider, "setDoubleValue:", value);
    return true;
}

bool libcocoa_slider_set_range(libcocoa_ref slider, double minimum, double maximum)
{
    if (!is_slider(slider) || !valid_range(minimum, maximum)) return false;
    id native = (id)slider;
    double previous = get_value(native, "doubleValue");
    if (minimum >= get_value(native, "maxValue")) {
        set_value(native, "setMaxValue:", maximum);
        set_value(native, "setMinValue:", minimum);
    } else {
        set_value(native, "setMinValue:", minimum);
        set_value(native, "setMaxValue:", maximum);
    }
    set_value(native, "setDoubleValue:", fmin(fmax(previous, minimum), maximum));
    return true;
}

bool libcocoa_slider_set_ticks(libcocoa_ref slider, size_t count, bool snap)
{
    id native = (id)slider;
    if (count == 1 || count > LONG_MAX || !is_slider(slider)) {
        return false;
    }
    ((void (*)(id, SEL, NSInteger))objc_msgSend)(native, sel_registerName("setNumberOfTickMarks:"), (NSInteger)count);
    ((void (*)(id, SEL, BOOL))objc_msgSend)(native, sel_registerName("setAllowsTickMarkValuesOnly:"), snap && count);
    return true;
}

size_t libcocoa_slider_tick_values(libcocoa_ref slider, double *values, size_t capacity)
{
    if (!is_slider(slider)) return 0;
    id native = (id)slider;
    NSInteger count = ((NSInteger (*)(id, SEL))objc_msgSend)(native, sel_registerName("numberOfTickMarks"));
    size_t available = count > 0 ? (size_t)count : 0;
    if (values && capacity) {
        SEL get = sel_registerName("tickMarkValueAtIndex:");
        for (size_t index = 0; index < available && index < capacity; ++index) {
            values[index] = ((double (*)(id, SEL, NSInteger))objc_msgSend)(native, get, (NSInteger)index);
        }
    }
    return available;
}

bool libcocoa_slider_set_tick_position(libcocoa_ref slider, libcocoa_slider_tick_position position)
{
    if (!is_slider(slider) || (position != LIBCOCOA_SLIDER_TICKS_BELOW_OR_TRAILING &&
        position != LIBCOCOA_SLIDER_TICKS_ABOVE_OR_LEADING)) {
        return false;
    }
    ((void (*)(id, SEL, NSUInteger))objc_msgSend)((id)slider,
        sel_registerName("setTickMarkPosition:"), (NSUInteger)position);
    return true;
}

bool libcocoa_slider_set_vertical(libcocoa_ref slider, bool vertical)
{
    SEL set = sel_registerName("setVertical:");
    if (!is_slider(slider) || !class_getInstanceMethod(object_getClass((id)slider), set)) return false;
    id native = (id)slider;
    ((void (*)(id, SEL, BOOL))objc_msgSend)(native, set, vertical);
    ((void (*)(id, SEL))objc_msgSend)(native, sel_registerName("invalidateIntrinsicContentSize"));
    return true;
}

bool libcocoa_slider_set_track_fill_color(libcocoa_ref slider, const libcocoa_rgba *color)
{
    SEL set = sel_registerName("setTrackFillColor:");
    if (!is_slider(slider) || !class_getInstanceMethod(object_getClass((id)slider), set)) {
        return false;
    }
    id native_color = color ? libcocoa_color_make_srgb(*color) : nil;
    if (color && !native_color) {
        return false;
    }
    ((void (*)(id, SEL, id))objc_msgSend)((id)slider, set, native_color);
    return true;
}

bool libcocoa_slider_set_callback(libcocoa_ref slider, bool continuous, libcocoa_callback callback, void *context)
{
    if (!is_slider(slider) || !libcocoa_control_bind_action(slider, callback, context)) {
        return false;
    }
    if (callback) {
        ((void (*)(id, SEL, BOOL))objc_msgSend)((id)slider, sel_registerName("setContinuous:"), continuous);
    }
    return true;
}
