#include "libcocoa/interface.h"
#include "libcocoa/native.h"
#include "libcocoa/windows.h"

#include <objc/message.h>
#include <objc/runtime.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(value) do { if (!(value)) { \
    fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #value); exit(EXIT_FAILURE); } } while (0)

static id get(id object, const char *name) { return ((id (*)(id, SEL))objc_msgSend)(object, sel_registerName(name)); }

static id item_at(id menu, long index)
{
    return ((id (*)(id, SEL, long))objc_msgSend)(menu, sel_registerName("itemAtIndex:"), index);
}

static const char *title_of(id item)
{
    return ((const char *(*)(id, SEL))objc_msgSend)(get(item, "title"), sel_registerName("UTF8String"));
}

static bool separator(id item) { return ((bool (*)(id, SEL))objc_msgSend)(item, sel_registerName("isSeparatorItem")); }

static void nothing(void *context) { (void)context; }

int main(void)
{
    CHECK(libcocoa_application_initialize());
    libcocoa_menu_command(NULL, "Quit", "q", nothing, NULL, NULL);
    libcocoa_menu_application_command("Settings", ",", nothing, NULL, NULL);
    libcocoa_menu_application_command("Other", "", nothing, NULL, NULL);

    id application = get((id)objc_getClass("NSApplication"), "sharedApplication");
    id menu = get(item_at(get(application, "mainMenu"), 0), "submenu");
    CHECK(((long (*)(id, SEL))objc_msgSend)(menu, sel_registerName("numberOfItems")) == 4);
    CHECK(!strcmp(title_of(item_at(menu, 0)), "Settings"));
    CHECK(!strcmp(title_of(item_at(menu, 1)), "Other"));
    CHECK(separator(item_at(menu, 2)));
    CHECK(!strcmp(title_of(item_at(menu, 3)), "Quit"));

    /* A separator goes between items, never first and never twice. */
    libcocoa_menu_separator("Group");
    libcocoa_menu_command("Group", "One", "", nothing, NULL, NULL);
    libcocoa_menu_separator("Group");
    libcocoa_menu_separator("Group");
    libcocoa_menu_command("Group", "Two", "", nothing, NULL, NULL);
    id group = get(item_at(get(application, "mainMenu"), 1), "submenu");
    CHECK(((long (*)(id, SEL))objc_msgSend)(group, sel_registerName("numberOfItems")) == 3);
    CHECK(!strcmp(title_of(item_at(group, 0)), "One") && separator(item_at(group, 1)) &&
          !strcmp(title_of(item_at(group, 2)), "Two"));
    return EXIT_SUCCESS;
}
