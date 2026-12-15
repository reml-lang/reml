#ifndef LIBCOCOA_DATE_PICKER_H
#define LIBCOCOA_DATE_PICKER_H

#include "panels.h"

#ifdef __cplusplus
extern "C" {
#endif

/* Main thread. Creates an owned date-and-time picker in the user's local
 * time zone. Values are CFAbsoluteTime seconds from 2001-01-01 00:00 UTC. */
libcocoa_ref libcocoa_date_picker_create(double date);
/* Reads the current date value, or returns NaN for an invalid picker. */
double libcocoa_date_picker_date(libcocoa_ref picker);
/* Invalid input or a value outside the configured limits returns false
 * and leaves the current value in place. */
bool libcocoa_date_picker_set_date(libcocoa_ref picker, double date);
/* Sets inclusive limits in CFAbsoluteTime and moves the current value to
 * the nearest limit if necessary. Both limits must be finite and ordered.
 * On failure the limits and current value stay unchanged. */
bool libcocoa_date_picker_set_limits(libcocoa_ref picker, double minimum, double maximum);
/* Displays dates in the named time zone, such as "Asia/Tokyo". NULL
 * restores the system time zone. Invalid names leave the picker unchanged;
 * changing the zone preserves absolute dates and limits. */
bool libcocoa_date_picker_set_time_zone(libcocoa_ref picker, const char *name);
/* Applies a nonempty UTF-8 locale identifier, such as "en_GB".
 * Pass NULL to restore AppKit's current locale. Absolute dates and limits
 * stay unchanged. */
bool libcocoa_date_picker_set_locale(libcocoa_ref picker, const char *identifier);
/* Applies a Core Foundation calendar identifier such as "japanese".
 * Pass NULL to restore the system calendar. Unsupported identifiers leave
 * the picker unchanged. Absolute dates and limits stay in place. */
bool libcocoa_date_picker_set_calendar(libcocoa_ref picker, const char *identifier);

typedef enum {
    LIBCOCOA_DATE_PICKER_DATE_AND_TIME,
    LIBCOCOA_DATE_PICKER_DATE_ONLY,
    LIBCOCOA_DATE_PICKER_TIME_ONLY
} libcocoa_date_picker_components;
/* Chooses which parts of a date the picker displays and lets the user edit.
 * Changing the display leaves the date value and limits in place. */
bool libcocoa_date_picker_set_components(libcocoa_ref picker, libcocoa_date_picker_components components);

typedef enum {
    LIBCOCOA_DATE_PICKER_FIELD,
    LIBCOCOA_DATE_PICKER_CALENDAR
} libcocoa_date_picker_style;
/* Changes the native presentation without changing the date or limits.
 * The field style includes a stepper. The calendar style uses a calendar
 * for enabled date components and a clock for enabled time components. */
bool libcocoa_date_picker_set_style(libcocoa_ref picker, libcocoa_date_picker_style style);
/* Shows or hides the date field's native bezel. Keeps its date, range,
 * and action. The graphical calendar may ignore this setting. */
bool libcocoa_date_picker_set_bezeled(libcocoa_ref picker, bool bezeled);
/* Registers a callback for AppKit date picker actions. Reading or setting
 * the date directly does not send an action. Keep context alive while
 * registered. Pass NULL to clear, including from inside the callback. */
bool libcocoa_date_picker_set_callback(libcocoa_ref picker, libcocoa_callback callback, void *context);

#ifdef __cplusplus
}
#endif

#endif
