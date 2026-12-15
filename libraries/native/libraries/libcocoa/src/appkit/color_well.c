#include "color_internal.h"
#include "control_action.h"

#include <math.h>

static bool fraction(double value)
{
    return isfinite(value) && value >= 0 && value <= 1;
}

id libcocoa_color_make_srgb(libcocoa_rgba color)
{
    if (!fraction(color.red) || !fraction(color.green) || !fraction(color.blue) || !fraction(color.alpha)) {
        return nil;
    }
    Class cls = objc_getClass("NSColor");
    SEL create = sel_registerName("colorWithSRGBRed:green:blue:alpha:");
    if (!class_getClassMethod(cls, create)) {
        return nil;
    }
    return ((id (*)(Class, SEL, CGFloat, CGFloat, CGFloat, CGFloat))objc_msgSend)(
        cls, create, color.red, color.green, color.blue, color.alpha);
}

static bool is_color_well(libcocoa_ref well)
{
    return ((BOOL (*)(id, SEL, Class))objc_msgSend)(
        (id)well, sel_registerName("isKindOfClass:"), objc_getClass("NSColorWell"));
}

static void apply_color(id well, id color)
{
    ((void (*)(id, SEL, id))objc_msgSend)(well, sel_registerName("setColor:"), color);
}

libcocoa_ref libcocoa_color_well_create(libcocoa_rgba initial)
{
    id color = libcocoa_color_make_srgb(initial);
    if (!color) {
        return NULL;
    }
    id well = ((id (*)(Class, SEL))objc_msgSend)(objc_getClass("NSColorWell"), sel_registerName("alloc"));
    well = ((id (*)(id, SEL, CGRect))objc_msgSend)(well, sel_registerName("initWithFrame:"),
        CGRectMake(0, 0, 48, 28));
    apply_color(well, color);
    return (libcocoa_ref)well;
}

bool libcocoa_color_well_set_rgba(libcocoa_ref well, libcocoa_rgba color)
{
    if (!is_color_well(well)) {
        return false;
    }
    id native = libcocoa_color_make_srgb(color);
    if (!native) {
        return false;
    }
    apply_color((id)well, native);
    return true;
}

bool libcocoa_color_well_set_supports_alpha(libcocoa_ref well, bool supports_alpha)
{
    SEL set = sel_registerName("setSupportsAlpha:");
    if (!is_color_well(well) || !class_getInstanceMethod(object_getClass((id)well), set)) return false;
    ((void (*)(id, SEL, BOOL))objc_msgSend)((id)well, set, supports_alpha);
    return true;
}

bool libcocoa_color_well_get_rgba(libcocoa_ref well, libcocoa_rgba *color)
{
    if (!color || !is_color_well(well)) {
        return false;
    }
    id native = ((id (*)(id, SEL))objc_msgSend)((id)well, sel_registerName("color"));
    id space = ((id (*)(Class, SEL))objc_msgSend)(objc_getClass("NSColorSpace"), sel_registerName("sRGBColorSpace"));
    native = ((id (*)(id, SEL, id))objc_msgSend)(native, sel_registerName("colorUsingColorSpace:"), space);
    if (!native) {
        return false;
    }

    CGFloat red, green, blue, alpha;
    ((void (*)(id, SEL, CGFloat *, CGFloat *, CGFloat *, CGFloat *))objc_msgSend)(
        native, sel_registerName("getRed:green:blue:alpha:"), &red, &green, &blue, &alpha);
    *color = (libcocoa_rgba){red, green, blue, alpha};
    return true;
}

bool libcocoa_color_well_set_callback(libcocoa_ref well, libcocoa_callback callback, void *context)
{
    return is_color_well(well) && libcocoa_control_bind_action(well, callback, context);
}
