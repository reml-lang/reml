#include <libcocoa/context_menu.h>
#include <libcocoa/libcocoa.h>
#include <libcocoa/views.h>

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(condition) do { \
    if (!(condition)) { \
        fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #condition); \
        return EXIT_FAILURE; \
    } \
} while (0)

static void call(void *context)
{
    ++*(int *)context;
}

static id view_menu(libcocoa_ref view)
{
    return ((id (*)(id, SEL))objc_msgSend)((id)view, sel_registerName("menu"));
}

int main(void)
{
    libcocoa_ref pool = libcocoa_pool_create();
    CHECK(NSApplication_sharedApplication());
    int first = 0, second = 0;
    libcocoa_context_menu_item items[] = {{"Fit", call, &first}, {"原寸", call, &second}};
    CHECK(!libcocoa_context_menu_create(items, 0));
    const libcocoa_context_menu_item invalid = {"Invalid", NULL, NULL};
    CHECK(!libcocoa_context_menu_create(&invalid, 1));
    libcocoa_ref view = libcocoa_view_create(0, 0, 100, 100);
    libcocoa_ref menu = libcocoa_context_menu_create(items, 2);
    CHECK(view && menu && libcocoa_view_set_context_menu(view, menu));
    CHECK(!libcocoa_view_set_context_menu(view, view));
    BOOL (*get_flag)(id, SEL) = (BOOL (*)(id, SEL))objc_msgSend;
    id (*item_at)(id, SEL, NSInteger) = (id (*)(id, SEL, NSInteger))objc_msgSend;
    id item = item_at((id)menu, sel_registerName("itemAtIndex:"), 1);
    CHECK(!get_flag((id)menu, sel_registerName("autoenablesItems")));
    CHECK(!libcocoa_context_menu_set_item_enabled(view, 0, false));
    CHECK(!libcocoa_context_menu_set_item_enabled(menu, 2, false));
    CHECK(libcocoa_context_menu_set_item_enabled(menu, 1, false));
    CHECK(!get_flag(item, sel_registerName("isEnabled")));
    CHECK(libcocoa_context_menu_set_item_enabled(menu, 1, true));
    CHECK(get_flag(item, sel_registerName("isEnabled")));
    char title[] = "元の大きさ";
    CHECK(libcocoa_context_menu_set_item_title(menu, 1, title));
    memset(title, 'x', sizeof(title) - 1);
    CHECK(!libcocoa_context_menu_set_item_title(menu, 2, "Bad index"));
    CHECK(!libcocoa_context_menu_set_item_title(menu, 1, "\xff"));
    id actual = ((id (*)(id, SEL))objc_msgSend)(item, sel_registerName("title"));
    CHECK(strcmp(NSString_UTF8String(actual), "元の大きさ") == 0);
    libcocoa_context_menu_item split[] = {{"A", call, &first}, {NULL, NULL, NULL}, {"B", call, &second}};
    libcocoa_ref divided = libcocoa_context_menu_create(split, 3);
    CHECK(divided);
    CHECK(((NSInteger (*)(id, SEL))objc_msgSend)((id)divided, sel_registerName("numberOfItems")) == 3);
    CHECK(get_flag(item_at((id)divided, sel_registerName("itemAtIndex:"), 1), sel_registerName("isSeparatorItem")));
    CHECK(!libcocoa_context_menu_popup(view, view, 0, 0) && !libcocoa_context_menu_popup(divided, menu, 0, 0));
    libcocoa_release(divided);
    libcocoa_release(menu);
    CHECK(view_menu(view));
    ((void (*)(id, SEL, NSInteger))objc_msgSend)(view_menu(view), sel_registerName("performActionForItemAtIndex:"), 1);
    CHECK(first == 0 && second == 1);
    CHECK(libcocoa_view_set_context_menu(view, NULL));
    CHECK(!view_menu(view));
    libcocoa_release(view);
    libcocoa_pool_drain(pool);
    return EXIT_SUCCESS;
}
