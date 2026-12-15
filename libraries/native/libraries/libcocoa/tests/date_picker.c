#include <libcocoa/date_picker.h>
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
    CHECK(!libcocoa_date_picker_create(INFINITY));
    CHECK(isnan(libcocoa_date_picker_date(NULL)));
    libcocoa_ref picker = libcocoa_date_picker_create(-86400.5);
    CHECK(picker && libcocoa_date_picker_date(picker) == -86400.5);
    CHECK(libcocoa_date_picker_set_date(picker, 3600.25));
    CHECK(!libcocoa_date_picker_set_date(picker, NAN));
    CHECK(libcocoa_date_picker_date(picker) == 3600.25);
    CHECK(libcocoa_date_picker_set_date(picker, 0));
    CHECK(libcocoa_date_picker_date(picker) == 0);
    CHECK(!libcocoa_date_picker_set_limits(NULL, 0, 1));
    CHECK(!libcocoa_date_picker_set_limits(picker, 1, 0));
    CHECK(!libcocoa_date_picker_set_limits(picker, -INFINITY, 0));
    CHECK(libcocoa_date_picker_set_limits(picker, 100, 200));
    CHECK(libcocoa_date_picker_date(picker) == 100);
    CHECK(!libcocoa_date_picker_set_date(picker, 99));
    CHECK(libcocoa_date_picker_set_date(picker, 200));
    CHECK(!libcocoa_date_picker_set_limits(picker, 250, NAN));
    CHECK(!libcocoa_date_picker_set_date(picker, 201));
    CHECK(libcocoa_date_picker_set_limits(picker, -40, -20));
    CHECK(libcocoa_date_picker_date(picker) == -20);
    CHECK(libcocoa_date_picker_set_limits(picker, 10, 10));
    CHECK(libcocoa_date_picker_date(picker) == 10);
    CHECK(!libcocoa_date_picker_set_date(picker, 11));
    SEL elements = sel_registerName("datePickerElements");
    CHECK(libcocoa_date_picker_set_components(picker, LIBCOCOA_DATE_PICKER_TIME_ONLY));
    CHECK(((NSUInteger (*)(id, SEL))objc_msgSend)((id)picker, elements) == 0x000e);
    CHECK(!libcocoa_date_picker_set_components(picker, (libcocoa_date_picker_components)99));
    CHECK(((NSUInteger (*)(id, SEL))objc_msgSend)((id)picker, elements) == 0x000e);
    CHECK(libcocoa_date_picker_set_components(picker, LIBCOCOA_DATE_PICKER_DATE_ONLY));
    CHECK(((NSUInteger (*)(id, SEL))objc_msgSend)((id)picker, elements) == 0x00e0);
    CHECK(libcocoa_date_picker_date(picker) == 10 && !libcocoa_date_picker_set_date(picker, 11));
    SEL style = sel_registerName("datePickerStyle");
    CHECK(libcocoa_date_picker_set_style(picker, LIBCOCOA_DATE_PICKER_CALENDAR));
    CHECK(((NSUInteger (*)(id, SEL))objc_msgSend)((id)picker, style) == 1);
    CHECK(!libcocoa_date_picker_set_style(picker, (libcocoa_date_picker_style)99));
    CHECK(((NSUInteger (*)(id, SEL))objc_msgSend)((id)picker, style) == 1);
    CHECK(libcocoa_date_picker_set_style(picker, LIBCOCOA_DATE_PICKER_FIELD));
    CHECK(((NSUInteger (*)(id, SEL))objc_msgSend)((id)picker, style) == 0);
    CHECK(libcocoa_date_picker_date(picker) == 10 && !libcocoa_date_picker_set_date(picker, 11));
    unsigned calls = 0;
    CHECK(!libcocoa_date_picker_set_callback(NULL, count_action, &calls));
    CHECK(libcocoa_date_picker_set_callback(picker, count_action, &calls));
    SEL get_zone = sel_registerName("timeZone");
    id (*get_object)(id, SEL) = (id (*)(id, SEL))objc_msgSend;
    id original_zone = get_object((id)picker, get_zone);
    CHECK(libcocoa_date_picker_set_time_zone(picker, "Asia/Tokyo"));
    CFTimeZoneRef zone = (CFTimeZoneRef)get_object((id)picker, get_zone);
    CHECK(zone && CFTimeZoneGetSecondsFromGMT(zone, 10) == 9 * 3600);
    CHECK(!libcocoa_date_picker_set_time_zone(picker, "libcocoa/unknown-zone"));
    CHECK(!libcocoa_date_picker_set_time_zone(picker, "\xff"));
    CHECK(zone == (CFTimeZoneRef)get_object((id)picker, get_zone));
    CHECK(libcocoa_date_picker_date(picker) == 10 && !libcocoa_date_picker_set_date(picker, 11));
    CHECK(libcocoa_date_picker_set_time_zone(picker, NULL));
    id restored_zone = get_object((id)picker, get_zone);
    CHECK(restored_zone == original_zone || ((BOOL (*)(id, SEL, id))objc_msgSend)(
        restored_zone, sel_registerName("isEqual:"), original_zone));
    CHECK(calls == 0);
    SEL get_locale = sel_registerName("locale");
    id original_locale = get_object((id)picker, get_locale);
    CHECK(!libcocoa_date_picker_set_locale(NULL, "en_GB"));
    CHECK(libcocoa_date_picker_set_locale(picker, "en_GB"));
    CFLocaleRef locale = (CFLocaleRef)get_object((id)picker, get_locale);
    CHECK(locale && CFEqual(CFLocaleGetIdentifier(locale), CFSTR("en_GB")));
    CHECK(!libcocoa_date_picker_set_locale(picker, ""));
    CHECK(!libcocoa_date_picker_set_locale(picker, "\xff"));
    CHECK(locale == (CFLocaleRef)get_object((id)picker, get_locale));
    CHECK(libcocoa_date_picker_set_locale(picker, NULL));
    id restored_locale = get_object((id)picker, get_locale);
    CHECK(restored_locale == original_locale || ((BOOL (*)(id, SEL, id))objc_msgSend)(
        restored_locale, sel_registerName("isEqual:"), original_locale));
    CHECK(libcocoa_date_picker_date(picker) == 10 && !libcocoa_date_picker_set_date(picker, 11));
    SEL get_calendar = sel_registerName("calendar");
    id original_calendar = get_object((id)picker, get_calendar);
    CHECK(!libcocoa_date_picker_set_calendar(NULL, "japanese"));
    CHECK(libcocoa_date_picker_set_calendar(picker, "buddhist"));
    CFCalendarRef calendar = (CFCalendarRef)get_object((id)picker, get_calendar);
    CHECK(calendar && CFEqual(CFCalendarGetIdentifier(calendar), kCFBuddhistCalendar));
    CHECK(!libcocoa_date_picker_set_calendar(picker, "libcocoa/invalid-calendar"));
    CHECK(!libcocoa_date_picker_set_calendar(picker, "\xff"));
    CHECK(calendar == (CFCalendarRef)get_object((id)picker, get_calendar));
    CHECK(libcocoa_date_picker_set_calendar(picker, NULL));
    id restored_calendar = get_object((id)picker, get_calendar);
    CHECK(restored_calendar == original_calendar || ((BOOL (*)(id, SEL, id))objc_msgSend)(
        restored_calendar, sel_registerName("isEqual:"), original_calendar));
    CHECK(libcocoa_date_picker_date(picker) == 10 && !libcocoa_date_picker_set_date(picker, 11));
    SEL get_bezeled = sel_registerName("isBezeled");
    BOOL (*get_flag)(id, SEL) = (BOOL (*)(id, SEL))objc_msgSend;
    CHECK(!libcocoa_date_picker_set_bezeled(NULL, false));
    CHECK(libcocoa_date_picker_set_bezeled(picker, true) && get_flag((id)picker, get_bezeled));
    CHECK(libcocoa_date_picker_set_bezeled(picker, false) && !get_flag((id)picker, get_bezeled));
    CHECK(libcocoa_date_picker_date(picker) == 10 && !libcocoa_date_picker_set_date(picker, 11));
    CHECK(libcocoa_date_picker_set_date(picker, 10) && calls == 0);
    id native = (id)picker;
    id target = ((id (*)(id, SEL))objc_msgSend)(native, sel_registerName("target"));
    SEL action = ((SEL (*)(id, SEL))objc_msgSend)(native, sel_registerName("action"));
    CHECK(target && action);
    ((void (*)(id, SEL, id))objc_msgSend)(target, action, native);
    CHECK(calls == 1);
    CHECK(libcocoa_date_picker_set_callback(picker, NULL, NULL));
    CHECK(!((SEL (*)(id, SEL))objc_msgSend)(native, sel_registerName("action")));
    libcocoa_release(picker);
    libcocoa_pool_drain(pool);
    return EXIT_SUCCESS;
}
