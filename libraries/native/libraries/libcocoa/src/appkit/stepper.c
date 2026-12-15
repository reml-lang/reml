#include "libcocoa/stepper.h"
#include "libcocoa/common/types.h"
#include "control_action.h"

#include <math.h>

static bool is_stepper(libcocoa_ref stepper)
{
    return ((BOOL (*)(id, SEL, Class))objc_msgSend)(
        (id)stepper, sel_registerName("isKindOfClass:"), objc_getClass("NSStepper"));
}

static double get_value(libcocoa_ref stepper, const char *selector)
{
    return ((double (*)(id, SEL))objc_msgSend)((id)stepper, sel_registerName(selector));
}

static void set_value(id stepper, const char *selector, double value)
{
    ((void (*)(id, SEL, double))objc_msgSend)(stepper, sel_registerName(selector), value);
}

static bool valid_range(double minimum, double maximum)
{
    return isfinite(minimum) && isfinite(maximum) && minimum < maximum;
}

libcocoa_ref libcocoa_stepper_create(double minimum, double maximum, double value, double increment)
{
    if (!valid_range(minimum, maximum) ||
        !isfinite(value) || value < minimum || value > maximum ||
        !isfinite(increment) || increment <= 0) {
        return NULL;
    }
    id stepper = ((id (*)(Class, SEL))objc_msgSend)(objc_getClass("NSStepper"), sel_registerName("alloc"));
    stepper = ((id (*)(id, SEL, CGRect))objc_msgSend)(stepper, sel_registerName("initWithFrame:"),
        CGRectMake(0, 0, 20, 28));
    set_value(stepper, "setMinValue:", minimum);
    set_value(stepper, "setMaxValue:", maximum);
    set_value(stepper, "setIncrement:", increment);
    set_value(stepper, "setDoubleValue:", value);
    libcocoa_stepper_set_wraps((libcocoa_ref)stepper, false);
    return (libcocoa_ref)stepper;
}

double libcocoa_stepper_value(libcocoa_ref stepper)
{
    return is_stepper(stepper) ? get_value(stepper, "doubleValue") : NAN;
}

bool libcocoa_stepper_set_value(libcocoa_ref stepper, double value)
{
    if (!is_stepper(stepper) || !isfinite(value) ||
        value < get_value(stepper, "minValue") || value > get_value(stepper, "maxValue")) {
        return false;
    }
    set_value((id)stepper, "setDoubleValue:", value);
    return true;
}

bool libcocoa_stepper_set_range(libcocoa_ref stepper, double minimum, double maximum)
{
    if (!is_stepper(stepper) || !valid_range(minimum, maximum)) {
        return false;
    }
    double previous = get_value(stepper, "doubleValue");
    if (minimum >= get_value(stepper, "maxValue")) {
        set_value((id)stepper, "setMaxValue:", maximum);
        set_value((id)stepper, "setMinValue:", minimum);
    } else {
        set_value((id)stepper, "setMinValue:", minimum);
        set_value((id)stepper, "setMaxValue:", maximum);
    }
    set_value((id)stepper, "setDoubleValue:", fmin(fmax(previous, minimum), maximum));
    return true;
}

bool libcocoa_stepper_set_increment(libcocoa_ref stepper, double increment)
{
    if (!is_stepper(stepper) || !isfinite(increment) || increment <= 0) return false;
    set_value((id)stepper, "setIncrement:", increment);
    return true;
}

bool libcocoa_stepper_set_callback(libcocoa_ref stepper, libcocoa_callback callback, void *context)
{
    return is_stepper(stepper) && libcocoa_control_bind_action(stepper, callback, context);
}

bool libcocoa_stepper_set_wraps(libcocoa_ref stepper, bool wraps)
{
    if (!is_stepper(stepper)) return false;
    ((void (*)(id, SEL, BOOL))objc_msgSend)((id)stepper, sel_registerName("setValueWraps:"), wraps);
    return true;
}

bool libcocoa_stepper_set_autorepeat(libcocoa_ref stepper, bool enabled)
{
    if (!is_stepper(stepper)) return false;
    ((void (*)(id, SEL, BOOL))objc_msgSend)((id)stepper, sel_registerName("setAutorepeat:"), enabled);
    return true;
}
