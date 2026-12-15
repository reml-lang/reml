#include "libcocoa/level_indicator.h"
#include "libcocoa/common/types.h"
#include "color_internal.h"

#include <limits.h>
#include <math.h>

enum { ContinuousCapacity = 1 };

static bool valid_fraction(double fraction)
{
    return isfinite(fraction) && fraction >= 0 && fraction <= 1;
}

static void set_value(id indicator, const char *selector, double value)
{
    ((void (*)(id, SEL, double))objc_msgSend)(indicator, sel_registerName(selector), value);
}

static bool is_level_indicator(libcocoa_ref indicator)
{
    return ((BOOL (*)(id, SEL, Class))objc_msgSend)((id)indicator, sel_registerName("isKindOfClass:"),
        objc_getClass("NSLevelIndicator"));
}

libcocoa_ref libcocoa_capacity_indicator_create(double warning, double critical)
{
    if (!valid_fraction(warning) || !valid_fraction(critical) || warning > critical) {
        return NULL;
    }
    Class cls = objc_getClass("NSLevelIndicator");
    SEL set_style = sel_registerName("setLevelIndicatorStyle:");
    if (!class_getInstanceMethod(cls, set_style)) {
        return NULL;
    }
    id level = ((id (*)(Class, SEL))objc_msgSend)(cls, sel_registerName("alloc"));
    level = ((id (*)(id, SEL, CGRect))objc_msgSend)(level, sel_registerName("initWithFrame:"),
        CGRectMake(0, 0, 160, 20));
    ((void (*)(id, SEL, NSUInteger))objc_msgSend)(level, set_style, ContinuousCapacity);
    SEL set_editable = sel_registerName("setEditable:");
    if (class_getInstanceMethod(cls, set_editable)) {
        ((void (*)(id, SEL, BOOL))objc_msgSend)(level, set_editable, NO);
    }
    set_value(level, "setMinValue:", 0);
    set_value(level, "setMaxValue:", 1);
    set_value(level, "setDoubleValue:", 0);
    libcocoa_capacity_indicator_set_thresholds((libcocoa_ref)level, warning, critical);
    return (libcocoa_ref)level;
}

bool libcocoa_capacity_indicator_set_fraction(libcocoa_ref indicator, double fraction)
{
    id level = (id)indicator;
    if (!valid_fraction(fraction) || !is_level_indicator(indicator)) {
        return false;
    }
    set_value(level, "setDoubleValue:", fraction);
    return true;
}

bool libcocoa_capacity_indicator_set_ticks(libcocoa_ref indicator, size_t count, size_t major)
{
    if (!is_level_indicator(indicator) || major > count || count > LONG_MAX) return false;
    id level = (id)indicator;
    void (*set)(id, SEL, NSInteger) = (void (*)(id, SEL, NSInteger))objc_msgSend;
    SEL major_ticks = sel_registerName("setNumberOfMajorTickMarks:");
    set(level, major_ticks, 0);
    set(level, sel_registerName("setNumberOfTickMarks:"), (NSInteger)count);
    set(level, major_ticks, (NSInteger)major);
    return true;
}

bool libcocoa_capacity_indicator_set_colors(libcocoa_ref indicator, const libcocoa_rgba *normal,
                                            const libcocoa_rgba *warning, const libcocoa_rgba *critical)
{
    if (!is_level_indicator(indicator)) return false;
    id level = (id)indicator;
    Class cls = object_getClass(level);
    const SEL setters[] = {sel_registerName("setFillColor:"), sel_registerName("setWarningFillColor:"),
        sel_registerName("setCriticalFillColor:")};
    const libcocoa_rgba *colors[] = {normal, warning, critical};
    id native[3];
    for (size_t index = 0; index < sizeof(native) / sizeof(native[0]); ++index) {
        if (!class_getInstanceMethod(cls, setters[index])) return false;
        native[index] = colors[index] ? libcocoa_color_make_srgb(*colors[index]) : nil;
        if (colors[index] && !native[index]) return false;
    }
    for (size_t index = 0; index < sizeof(native) / sizeof(native[0]); ++index) {
        ((void (*)(id, SEL, id))objc_msgSend)(level, setters[index], native[index]);
    }
    return true;
}

bool libcocoa_capacity_indicator_set_thresholds(libcocoa_ref indicator, double warning, double critical)
{
    if (!is_level_indicator(indicator) || !valid_fraction(warning) || !valid_fraction(critical) || warning > critical) {
        return false;
    }
    id level = (id)indicator;
    double current_critical = ((double (*)(id, SEL))objc_msgSend)(level, sel_registerName("criticalValue"));
    if (warning > current_critical) {
        set_value(level, "setCriticalValue:", critical);
        set_value(level, "setWarningValue:", warning);
    } else {
        set_value(level, "setWarningValue:", warning);
        set_value(level, "setCriticalValue:", critical);
    }
    return true;
}
