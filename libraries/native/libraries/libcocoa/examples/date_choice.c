#include <libcocoa/date_picker.h>
#include <libcocoa/interface.h>
#include <libcocoa/windows.h>

#include <CoreFoundation/CoreFoundation.h>
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>

typedef struct {
    libcocoa_ref window;
    libcocoa_ref picker;
    libcocoa_ref label;
    libcocoa_ref date_only;
    libcocoa_ref calendar;
    libcocoa_ref utc;
    libcocoa_ref british_locale;
    libcocoa_ref japanese_calendar;
    libcocoa_ref flat;
} Example;

static void read_date(void *context)
{
    Example *example = context;
    double seconds = libcocoa_date_picker_date(example->picker) + kCFAbsoluteTimeIntervalSince1970;
    char text[80];
    struct tm utc;
    if (isfinite(seconds) && fabs(seconds) < (double)INT64_MAX) {
        time_t timestamp = (time_t)floor(seconds);
        if (gmtime_r(&timestamp, &utc) &&
            strftime(text, sizeof(text), "%Y-%m-%d %H:%M:%S UTC", &utc)) {
            libcocoa_control_text(example->label, text);
            return;
        }
    }
    libcocoa_control_text(example->label, "Date unavailable");
}

static void change_components(void *context)
{
    Example *example = context;
    libcocoa_date_picker_set_components(example->picker, libcocoa_checkbox_checked(example->date_only)
        ? LIBCOCOA_DATE_PICKER_DATE_ONLY : LIBCOCOA_DATE_PICKER_DATE_AND_TIME);
}

static void change_style(void *context)
{
    Example *example = context;
    libcocoa_date_picker_set_style(example->picker, libcocoa_checkbox_checked(example->calendar)
        ? LIBCOCOA_DATE_PICKER_CALENDAR : LIBCOCOA_DATE_PICKER_FIELD);
}

static void change_time_zone(void *context)
{
    Example *example = context;
    libcocoa_date_picker_set_time_zone(example->picker, libcocoa_checkbox_checked(example->utc) ? "UTC" : NULL);
}

static void change_locale(void *context)
{
    Example *example = context;
    libcocoa_date_picker_set_locale(example->picker,
        libcocoa_checkbox_checked(example->british_locale) ? "en_GB" : NULL);
}

static void change_calendar(void *context)
{
    Example *example = context;
    libcocoa_date_picker_set_calendar(example->picker,
        libcocoa_checkbox_checked(example->japanese_calendar) ? "japanese" : NULL);
}

static void change_bezel(void *context)
{
    Example *example = context;
    libcocoa_date_picker_set_bezeled(example->picker, !libcocoa_checkbox_checked(example->flat));
}

static void start(void *context)
{
    Example *example = context;
    example->window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 470, 350, "Date and Time");
    double now = floor(CFAbsoluteTimeGetCurrent());
    example->picker = libcocoa_date_picker_create(now);
    example->label = libcocoa_control_label("");
    example->date_only = libcocoa_control_checkbox("Date Only", false, change_components, example);
    example->calendar = libcocoa_control_checkbox("Calendar", false, change_style, example);
    example->utc = libcocoa_control_checkbox("UTC Display", false, change_time_zone, example);
    example->british_locale = libcocoa_control_checkbox("British Format", false, change_locale, example);
    example->japanese_calendar = libcocoa_control_checkbox("Japanese Calendar", false, change_calendar, example);
    example->flat = libcocoa_control_checkbox("Flat Field", false, change_bezel, example);
    if (!example->window || !example->label || !example->picker || !example->date_only || !example->calendar ||
        !example->utc || !example->british_locale || !example->japanese_calendar ||
        !example->flat || !libcocoa_date_picker_set_bezeled(example->picker, true) ||
        !libcocoa_date_picker_set_limits(example->picker, now, now + 7 * 86400) ||
        !libcocoa_date_picker_set_callback(example->picker, read_date, example)) {
        fputs("Could not create the date and time controls.\n", stderr);
        exit(EXIT_FAILURE);
    }
    read_date(example);
    libcocoa_ref range = libcocoa_control_label("Choose a time within the next seven days");
    const libcocoa_ref inputs[] = {example->date_only, example->calendar, example->utc};
    libcocoa_ref row = libcocoa_stack_create(false, 8, inputs, 3);
    const libcocoa_ref formats[] = {example->british_locale, example->japanese_calendar, example->flat};
    libcocoa_ref format_row = libcocoa_stack_create(false, 8, formats, 3);
    const libcocoa_ref header_items[] = {range, row, format_row, example->picker};
    libcocoa_ref header = libcocoa_stack_create(true, 8, header_items, 4);
    libcocoa_window_layout(example->window, header, example->label, 12, 8);
    libcocoa_release(header);
    libcocoa_release(range);
    libcocoa_release(row);
    libcocoa_release(format_row);
    libcocoa_window_minimum(example->window, 430, 330);
    libcocoa_window_center(example->window);
    libcocoa_window_focus(example->window);
}

static void shutdown(void *context)
{
    Example *example = context;
    libcocoa_date_picker_set_callback(example->picker, NULL, NULL);
    libcocoa_release(example->window);
    libcocoa_release(example->picker);
    libcocoa_release(example->label);
    libcocoa_release(example->date_only);
    libcocoa_release(example->calendar);
    libcocoa_release(example->utc);
    libcocoa_release(example->british_locale);
    libcocoa_release(example->japanese_calendar);
    libcocoa_release(example->flat);
}

int main(void)
{
    Example example = {0};
    const libcocoa_application_callbacks callbacks = {
        .quit_title = "Quit Date and Time", .quit_after_last_window = true,
        .start = start, .shutdown = shutdown, .context = &example,
    };
    libcocoa_application_run(&callbacks);
    return EXIT_SUCCESS;
}
