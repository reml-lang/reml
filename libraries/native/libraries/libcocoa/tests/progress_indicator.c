#include <libcocoa/libcocoa.h>
#include <libcocoa/progress_indicator.h>

#include <math.h>
#include <stdio.h>
#include <stdlib.h>

#define CHECK(condition) do { \
    if (!(condition)) { \
        fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #condition); \
        return EXIT_FAILURE; \
    } \
} while (0)

int main(void)
{
    libcocoa_ref pool = libcocoa_pool_create();
    CHECK(NSApplication_sharedApplication());
    libcocoa_ref progress = libcocoa_progress_indicator_create();
    CHECK(progress && libcocoa_progress_indicator_fraction(progress) == 0);
    CHECK(isnan(libcocoa_progress_indicator_fraction(NULL)));
    CHECK(!libcocoa_progress_indicator_set_fraction(NULL, 0));
    CHECK(libcocoa_progress_indicator_set_fraction(progress, 0.375));
    CHECK(!libcocoa_progress_indicator_set_fraction(progress, -0.1));
    CHECK(!libcocoa_progress_indicator_set_fraction(progress, 1.1));
    CHECK(!libcocoa_progress_indicator_set_fraction(progress, NAN));
    CHECK(!libcocoa_progress_indicator_set_fraction(progress, INFINITY));
    CHECK(libcocoa_progress_indicator_fraction(progress) == 0.375);
    CHECK(libcocoa_progress_indicator_set_fraction(progress, 1));
    CHECK(libcocoa_progress_indicator_fraction(progress) == 1);
    CHECK(libcocoa_progress_indicator_set_fraction(progress, 0));
    CHECK(libcocoa_progress_indicator_fraction(progress) == 0);
    SEL size = sel_registerName("controlSize");
    NSUInteger (*get_size)(id, SEL) = (NSUInteger (*)(id, SEL))objc_msgSend;
    CHECK(!libcocoa_progress_indicator_set_size(NULL, LIBCOCOA_CONTROL_SIZE_SMALL));
    CHECK(libcocoa_progress_indicator_set_size(progress, LIBCOCOA_CONTROL_SIZE_MINI));
    CHECK(get_size((id)progress, size) == 2);
    CHECK(!libcocoa_progress_indicator_set_size(progress, (libcocoa_control_size)99));
    CHECK(get_size((id)progress, size) == 2 && libcocoa_progress_indicator_fraction(progress) == 0);
    CHECK(!libcocoa_progress_spinner_set_running(progress, true));

    libcocoa_ref spinner = libcocoa_progress_spinner_create();
    BOOL (*flag)(id, SEL) = (BOOL (*)(id, SEL))objc_msgSend;
    SEL hidden = sel_registerName("isHidden");
    CHECK(spinner && flag((id)spinner, hidden));
    SEL indeterminate = sel_registerName("isIndeterminate");
    CHECK(!libcocoa_progress_indicator_set_indeterminate(NULL, true));
    CHECK(!libcocoa_progress_indicator_set_indeterminate(spinner, false));
    CHECK(libcocoa_progress_indicator_set_fraction(progress, 0.25));
    CHECK(libcocoa_progress_indicator_set_indeterminate(progress, true));
    CHECK(flag((id)progress, indeterminate));
    CHECK(libcocoa_progress_indicator_set_indeterminate(progress, false));
    CHECK(!flag((id)progress, indeterminate));
    CHECK(libcocoa_progress_indicator_fraction(progress) == 0.25);
    CHECK(flag((id)spinner, sel_registerName("isIndeterminate")));
    CHECK(libcocoa_progress_spinner_set_running(spinner, true));
    CHECK(!flag((id)spinner, hidden));
    CHECK(libcocoa_progress_spinner_set_running(spinner, false));
    CHECK(flag((id)spinner, hidden));
    CHECK(!libcocoa_progress_spinner_set_visible_when_stopped(progress, true));
    CHECK(libcocoa_progress_spinner_set_visible_when_stopped(spinner, true));
    CHECK(!flag((id)spinner, hidden));
    CHECK(libcocoa_progress_spinner_set_running(spinner, true));
    CHECK(libcocoa_progress_spinner_set_visible_when_stopped(spinner, false));
    CHECK(!flag((id)spinner, hidden));
    CHECK(libcocoa_progress_spinner_set_running(spinner, false));
    CHECK(flag((id)spinner, hidden));
    libcocoa_release(spinner);
    libcocoa_release(progress);
    libcocoa_pool_drain(pool);
    return EXIT_SUCCESS;
}
