#include "libcocoa/appearance.h"
#include "libcocoa/interface.h"

#include <stdio.h>
#include <stdlib.h>

#define CHECK(value) do { if (!(value)) { \
    fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #value); exit(EXIT_FAILURE); } } while (0)

static int calls;
static bool last;

static void changed(void *context, bool dark)
{
    (void)context;
    ++calls;
    last = dark;
}

int main(void)
{
    CHECK(libcocoa_application_initialize());
    CHECK(libcocoa_application_set_appearance(LIBCOCOA_APPEARANCE_LIGHT));
    CHECK(!libcocoa_application_is_dark());
    CHECK(libcocoa_application_observe_appearance(changed, NULL));
    CHECK(libcocoa_application_set_appearance(LIBCOCOA_APPEARANCE_DARK));
    CHECK(libcocoa_application_is_dark() && calls == 1 && last);
    CHECK(libcocoa_application_set_appearance(LIBCOCOA_APPEARANCE_DARK) && calls == 1);
    CHECK(libcocoa_application_set_appearance(LIBCOCOA_APPEARANCE_LIGHT));
    CHECK(calls == 2 && !last);
    CHECK(libcocoa_application_observe_appearance(NULL, NULL));
    CHECK(libcocoa_application_set_appearance(LIBCOCOA_APPEARANCE_DARK) && calls == 2);
    CHECK(libcocoa_application_set_appearance(LIBCOCOA_APPEARANCE_SYSTEM));
    CHECK(!libcocoa_application_set_appearance((libcocoa_window_appearance)9));
    return EXIT_SUCCESS;
}
