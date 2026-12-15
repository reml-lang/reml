#include "libcocoa/interface.h"
#include "libcocoa/preference_tabs.h"
#include "libcocoa/windows.h"

#include <objc/message.h>
#include <objc/runtime.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(value) do { if (!(value)) { \
    fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #value); exit(EXIT_FAILURE); } } while (0)

static id get(id object, const char *name) { return ((id (*)(id, SEL))objc_msgSend)(object, sel_registerName(name)); }

static const char *title_of(libcocoa_ref window)
{
    return ((const char *(*)(id, SEL))objc_msgSend)(get((id)window, "title"), sel_registerName("UTF8String"));
}

int main(void)
{
    CHECK(libcocoa_application_initialize());
    libcocoa_ref window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 400, 300, "before");
    libcocoa_ref one = libcocoa_control_label("one");
    const libcocoa_ref lines[] = {libcocoa_control_label("a"), libcocoa_control_label("b"),
                                  libcocoa_control_label("c"), libcocoa_control_label("d")};
    libcocoa_ref four = libcocoa_stack_create(true, 8, lines, 4);
    CHECK(window && one && four);
    CHECK(libcocoa_window_preference_tab(window) == -1);
    CHECK(!libcocoa_window_select_preference_tab(window, 0));

    const libcocoa_preference_pane repeated[] = {{"A", NULL, one}, {"B", NULL, one}};
    CHECK(!libcocoa_window_set_preference_tabs(window, repeated, 2, 400));
    const libcocoa_preference_pane panes[] = {{"First", "gearshape", one}, {"Second", NULL, four}};
    CHECK(!libcocoa_window_set_preference_tabs(window, panes, 0, 400));
    CHECK(!libcocoa_window_set_preference_tabs(window, panes, 2, 10));
    CHECK(!strcmp(title_of(window), "before"));

    CHECK(libcocoa_window_set_preference_tabs(window, panes, 2, 500));
    CHECK(!libcocoa_window_set_preference_tabs(window, panes, 2, 500));
    CHECK(libcocoa_window_preference_tab(window) == 0 && !strcmp(title_of(window), "First"));
    const libcocoa_window_metrics small = libcocoa_window_get_metrics(window);
    CHECK(small.width == 500);

    CHECK(libcocoa_window_select_preference_tab(window, 1));
    CHECK(libcocoa_window_preference_tab(window) == 1 && !strcmp(title_of(window), "Second"));
    const libcocoa_window_metrics tall = libcocoa_window_get_metrics(window);
    CHECK(tall.width == 500 && tall.height > small.height);
    CHECK(!libcocoa_window_select_preference_tab(window, 2));

    CHECK(libcocoa_window_select_preference_tab(window, 0));
    CHECK(libcocoa_window_get_metrics(window).height == small.height);
    return EXIT_SUCCESS;
}
