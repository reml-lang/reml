#include <libcocoa/interface.h>
#include <libcocoa/windows.h>

#include <stdio.h>
#include <stdlib.h>

#define CHECK(condition) do { \
    if (!(condition)) { \
        fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #condition); \
        return EXIT_FAILURE; \
    } \
} while (0)

static void answer(void *context, libcocoa_save_decision decision)
{
    (void)decision;
    ++*(unsigned *)context;
}

int main(void)
{
    libcocoa_ref pool = libcocoa_pool_create();
    CHECK(libcocoa_application_initialize());
    libcocoa_ref window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 320, 180, "Save Confirmation");
    CHECK(window);
    unsigned calls = 0;
    const char *labels[] = {"Save", "Discard", "Cancel"};
    CHECK(!libcocoa_window_confirm_save(NULL, "Save changes?", "", labels, answer, &calls));
    CHECK(!libcocoa_window_confirm_save(window, "Save changes?", "", labels, answer, &calls));
    libcocoa_window_focus(window);
    const char *invalid[] = {"Save", "\xff", "Cancel"};
    CHECK(!libcocoa_window_confirm_save(window, "Save changes?", "", invalid, answer, &calls));
    CHECK(!libcocoa_window_confirm_save(window, "Save changes?", "", labels, NULL, &calls));
    CHECK(!libcocoa_window_has_sheet(window) && calls == 0);
    libcocoa_window_close(window);
    libcocoa_release(window);
    libcocoa_pool_drain(pool);
    return EXIT_SUCCESS;
}
