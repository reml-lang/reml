#include "libcocoa/progress_indicator.h"
#include "libcocoa/common/types.h"

#include <math.h>

enum { BarStyle = 0, SpinningStyle = 1 };
static char spinner_running_key;

static void set_value(id indicator, const char *selector, double value)
{
    ((void (*)(id, SEL, double))objc_msgSend)(indicator, sel_registerName(selector), value);
}

static id create_indicator(CGRect frame, NSUInteger style)
{
    Class cls = objc_getClass("NSProgressIndicator");
    id indicator = ((id (*)(Class, SEL))objc_msgSend)(cls, sel_registerName("alloc"));
    indicator = ((id (*)(id, SEL, CGRect))objc_msgSend)(indicator, sel_registerName("initWithFrame:"),
        frame);
    ((void (*)(id, SEL, NSUInteger))objc_msgSend)(indicator, sel_registerName("setStyle:"), style);
    return indicator;
}

static bool is_indicator(id view)
{
    return ((BOOL (*)(id, SEL, Class))objc_msgSend)(
        view, sel_registerName("isKindOfClass:"), objc_getClass("NSProgressIndicator"));
}

static NSUInteger indicator_style(id view)
{
    return ((NSUInteger (*)(id, SEL))objc_msgSend)(view, sel_registerName("style"));
}

libcocoa_ref libcocoa_progress_indicator_create(void)
{
    id indicator = create_indicator(CGRectMake(0, 0, 160, 20), BarStyle);
    ((void (*)(id, SEL, BOOL))objc_msgSend)(indicator, sel_registerName("setIndeterminate:"), NO);
    set_value(indicator, "setMinValue:", 0);
    set_value(indicator, "setMaxValue:", 1);
    set_value(indicator, "setDoubleValue:", 0);
    return (libcocoa_ref)indicator;
}

bool libcocoa_progress_indicator_set_indeterminate(libcocoa_ref indicator, bool indeterminate)
{
    id native = (id)indicator;
    if (!is_indicator(native) || indicator_style(native) != BarStyle) {
        return false;
    }

    void (*animate)(id, SEL, id) = (void (*)(id, SEL, id))objc_msgSend;
    if (!indeterminate) {
        animate(native, sel_registerName("stopAnimation:"), nil);
    }
    ((void (*)(id, SEL, BOOL))objc_msgSend)(native, sel_registerName("setIndeterminate:"), indeterminate);
    if (indeterminate) {
        animate(native, sel_registerName("startAnimation:"), nil);
    }
    return true;
}

bool libcocoa_progress_indicator_set_fraction(libcocoa_ref indicator, double fraction)
{
    if (!indicator || !isfinite(fraction) || fraction < 0 || fraction > 1) {
        return false;
    }
    set_value((id)indicator, "setDoubleValue:", fraction);
    return true;
}

double libcocoa_progress_indicator_fraction(libcocoa_ref indicator)
{
    return indicator ? ((double (*)(id, SEL))objc_msgSend)((id)indicator, sel_registerName("doubleValue")) : NAN;
}

libcocoa_ref libcocoa_progress_spinner_create(void)
{
    id spinner = create_indicator(CGRectMake(0, 0, 24, 24), SpinningStyle);
    ((void (*)(id, SEL, BOOL))objc_msgSend)(spinner, sel_registerName("setIndeterminate:"), YES);
    libcocoa_progress_spinner_set_visible_when_stopped((libcocoa_ref)spinner, false);
    return (libcocoa_ref)spinner;
}

bool libcocoa_progress_indicator_set_size(libcocoa_ref indicator, libcocoa_control_size size)
{
    id native = (id)indicator;
    if (size < LIBCOCOA_CONTROL_SIZE_REGULAR || size > LIBCOCOA_CONTROL_SIZE_MINI || !is_indicator(native)) {
        return false;
    }
    ((void (*)(id, SEL, NSUInteger))objc_msgSend)(native, sel_registerName("setControlSize:"), size);
    ((void (*)(id, SEL))objc_msgSend)(native, sel_registerName("invalidateIntrinsicContentSize"));
    return true;
}

static bool is_spinner(id view)
{
    return is_indicator(view) && indicator_style(view) == SpinningStyle &&
        ((BOOL (*)(id, SEL))objc_msgSend)(view, sel_registerName("isIndeterminate"));
}

bool libcocoa_progress_spinner_set_running(libcocoa_ref spinner, bool running)
{
    id view = (id)spinner;
    if (!is_spinner(view)) return false;
    objc_setAssociatedObject(view, &spinner_running_key, running ? (id)kCFBooleanTrue : nil,
        OBJC_ASSOCIATION_RETAIN_NONATOMIC);
    BOOL keep_visible = ((BOOL (*)(id, SEL))objc_msgSend)(view, sel_registerName("isDisplayedWhenStopped"));
    SEL animation = sel_registerName(running ? "startAnimation:" : "stopAnimation:");
    ((void (*)(id, SEL, BOOL))objc_msgSend)(view, sel_registerName("setHidden:"), !running && !keep_visible);
    ((void (*)(id, SEL, id))objc_msgSend)(view, animation, nil);
    return true;
}

bool libcocoa_progress_spinner_set_visible_when_stopped(libcocoa_ref spinner, bool visible)
{
    id view = (id)spinner;
    if (!is_spinner(view)) return false;
    ((void (*)(id, SEL, BOOL))objc_msgSend)(view, sel_registerName("setDisplayedWhenStopped:"), visible);
    bool running = objc_getAssociatedObject(view, &spinner_running_key) != nil;
    ((void (*)(id, SEL, BOOL))objc_msgSend)(view, sel_registerName("setHidden:"), !running && !visible);
    return true;
}
