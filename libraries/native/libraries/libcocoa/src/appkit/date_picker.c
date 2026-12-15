#include "libcocoa/date_picker.h"
#include "libcocoa/common/types.h"
#include "control_action.h"

#include <math.h>

enum { TextFieldAndStepper = 0, ClockAndCalendar = 1, YearMonthDay = 0x00e0, HourMinuteSecond = 0x000e };

static bool is_date_picker(libcocoa_ref picker)
{
    return ((BOOL (*)(id, SEL, Class))objc_msgSend)(
        (id)picker, sel_registerName("isKindOfClass:"), objc_getClass("NSDatePicker"));
}

static double date_property(id picker, const char *name)
{
    CFDateRef value = (CFDateRef)((id (*)(id, SEL))objc_msgSend)(picker, sel_registerName(name));
    return value ? CFDateGetAbsoluteTime(value) : NAN;
}

static void set_date_property(id picker, const char *name, CFDateRef value)
{
    ((void (*)(id, SEL, id))objc_msgSend)(picker, sel_registerName(name), (id)value);
}

libcocoa_ref libcocoa_date_picker_create(double date)
{
    if (!isfinite(date)) {
        return NULL;
    }
    id picker = ((id (*)(Class, SEL))objc_msgSend)(objc_getClass("NSDatePicker"), sel_registerName("alloc"));
    picker = ((id (*)(id, SEL, CGRect))objc_msgSend)(picker, sel_registerName("initWithFrame:"),
        CGRectMake(0, 0, 240, 24));
    libcocoa_date_picker_set_style((libcocoa_ref)picker, LIBCOCOA_DATE_PICKER_FIELD);
    libcocoa_date_picker_set_components((libcocoa_ref)picker, LIBCOCOA_DATE_PICKER_DATE_AND_TIME);
    if (!libcocoa_date_picker_set_date((libcocoa_ref)picker, date)) {
        libcocoa_release((libcocoa_ref)picker);
        return NULL;
    }
    ((void (*)(id, SEL))objc_msgSend)(picker, sel_registerName("sizeToFit"));
    return (libcocoa_ref)picker;
}

double libcocoa_date_picker_date(libcocoa_ref picker)
{
    return is_date_picker(picker) ? date_property((id)picker, "dateValue") : NAN;
}

bool libcocoa_date_picker_set_date(libcocoa_ref picker, double date)
{
    if (!isfinite(date) || !is_date_picker(picker) ||
        date < date_property((id)picker, "minDate") || date > date_property((id)picker, "maxDate")) {
        return false;
    }
    CFDateRef value = CFDateCreate(kCFAllocatorDefault, date);
    if (!value) {
        return false;
    }
    set_date_property((id)picker, "setDateValue:", value);
    CFRelease(value);
    return true;
}

bool libcocoa_date_picker_set_limits(libcocoa_ref picker, double minimum, double maximum)
{
    if (!is_date_picker(picker) || !isfinite(minimum) || !isfinite(maximum) || minimum > maximum) {
        return false;
    }
    CFDateRef low = CFDateCreate(kCFAllocatorDefault, minimum);
    CFDateRef high = CFDateCreate(kCFAllocatorDefault, maximum);
    if (!low || !high) {
        if (low) CFRelease(low);
        if (high) CFRelease(high);
        return false;
    }
    id native = (id)picker;
    double current = date_property(native, "dateValue");
    set_date_property(native, "setMinDate:", NULL);
    set_date_property(native, "setMaxDate:", high);
    set_date_property(native, "setMinDate:", low);
    if (current < minimum) set_date_property(native, "setDateValue:", low);
    if (current > maximum) set_date_property(native, "setDateValue:", high);
    CFRelease(high);
    CFRelease(low);
    return true;
}

bool libcocoa_date_picker_set_time_zone(libcocoa_ref picker, const char *name)
{
    if (!is_date_picker(picker)) return false;
    CFTimeZoneRef zone = NULL;
    if (name) {
        CFStringRef identifier = (CFStringRef)libcocoa_string_from_utf8(name);
        if (!identifier) return false;
        zone = CFTimeZoneCreateWithName(NULL, identifier, false);
        if (!zone) return false;
    }
    ((void (*)(id, SEL, id))objc_msgSend)((id)picker, sel_registerName("setTimeZone:"), (id)zone);
    if (zone) CFRelease(zone);
    return true;
}

bool libcocoa_date_picker_set_locale(libcocoa_ref picker, const char *identifier)
{
    if (!is_date_picker(picker) || (identifier && !*identifier)) return false;
    CFLocaleRef locale = NULL;
    if (identifier) {
        CFStringRef name = (CFStringRef)libcocoa_string_from_utf8(identifier);
        if (!name) return false;
        locale = CFLocaleCreate(NULL, name);
        if (!locale) return false;
    }
    ((void (*)(id, SEL, id))objc_msgSend)((id)picker, sel_registerName("setLocale:"), (id)locale);
    if (locale) CFRelease(locale);
    ((void (*)(id, SEL))objc_msgSend)((id)picker, sel_registerName("invalidateIntrinsicContentSize"));
    return true;
}

bool libcocoa_date_picker_set_calendar(libcocoa_ref picker, const char *identifier)
{
    if (!is_date_picker(picker)) return false;
    CFCalendarRef calendar = NULL;
    if (identifier) {
        CFStringRef name = (CFStringRef)libcocoa_string_from_utf8(identifier);
        if (!name) return false;
        calendar = CFCalendarCreateWithIdentifier(NULL, name);
        if (!calendar) return false;
    }
    ((void (*)(id, SEL, id))objc_msgSend)((id)picker, sel_registerName("setCalendar:"), (id)calendar);
    if (calendar) CFRelease(calendar);
    ((void (*)(id, SEL))objc_msgSend)((id)picker, sel_registerName("invalidateIntrinsicContentSize"));
    return true;
}

bool libcocoa_date_picker_set_components(libcocoa_ref picker, libcocoa_date_picker_components components)
{
    NSUInteger elements;
    switch (components) {
        case LIBCOCOA_DATE_PICKER_DATE_AND_TIME: elements = YearMonthDay | HourMinuteSecond; break;
        case LIBCOCOA_DATE_PICKER_DATE_ONLY: elements = YearMonthDay; break;
        case LIBCOCOA_DATE_PICKER_TIME_ONLY: elements = HourMinuteSecond; break;
        default: return false;
    }
    if (!is_date_picker(picker)) return false;
    ((void (*)(id, SEL, NSUInteger))objc_msgSend)((id)picker, sel_registerName("setDatePickerElements:"), elements);
    ((void (*)(id, SEL))objc_msgSend)((id)picker, sel_registerName("invalidateIntrinsicContentSize"));
    return true;
}

bool libcocoa_date_picker_set_style(libcocoa_ref picker, libcocoa_date_picker_style style)
{
    if (!is_date_picker(picker) || (style != LIBCOCOA_DATE_PICKER_FIELD && style != LIBCOCOA_DATE_PICKER_CALENDAR)) {
        return false;
    }
    NSUInteger native = style == LIBCOCOA_DATE_PICKER_CALENDAR ? ClockAndCalendar : TextFieldAndStepper;
    ((void (*)(id, SEL, NSUInteger))objc_msgSend)((id)picker, sel_registerName("setDatePickerStyle:"), native);
    ((void (*)(id, SEL))objc_msgSend)((id)picker, sel_registerName("invalidateIntrinsicContentSize"));
    return true;
}

bool libcocoa_date_picker_set_bezeled(libcocoa_ref picker, bool bezeled)
{
    if (!is_date_picker(picker)) return false;
    ((void (*)(id, SEL, BOOL))objc_msgSend)((id)picker, sel_registerName("setBezeled:"), bezeled);
    return true;
}

bool libcocoa_date_picker_set_callback(libcocoa_ref picker, libcocoa_callback callback, void *context)
{
    return is_date_picker(picker) && libcocoa_control_bind_action(picker, callback, context);
}
