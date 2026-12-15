#include <libcocoa/libcocoa.h>
#include <libcocoa/popup_button.h>

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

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
    CHECK(!libcocoa_popup_button_create(NULL, 1));
    const char *const invalid[] = {"valid", "\xff"};
    CHECK(!libcocoa_popup_button_create(invalid, 2));
    libcocoa_ref empty = libcocoa_popup_button_create(NULL, 0);
    CHECK(empty && libcocoa_popup_button_selected_index(empty) == -1);
    CHECK(!libcocoa_popup_button_selected_title(empty));
    CHECK(!libcocoa_popup_button_select(empty, 0));
    CHECK(!libcocoa_popup_button_append(empty, "\xff"));
    CHECK(libcocoa_popup_button_selected_index(empty) == -1);
    CHECK(libcocoa_popup_button_append(empty, "初めて"));
    CHECK(libcocoa_popup_button_selected_index(empty) == 0);
    CHECK(strcmp(libcocoa_popup_button_selected_title(empty), "初めて") == 0);
    CHECK(libcocoa_popup_button_remove(empty, 0));
    CHECK(!libcocoa_popup_button_remove(empty, 0));
    CHECK(libcocoa_popup_button_selected_index(empty) == -1);
    libcocoa_release(empty);

    char text[] = "抹茶";
    const char *const labels[] = {text, "", "抹茶"};
    libcocoa_ref popup = libcocoa_popup_button_create(labels, 3);
    CHECK(popup);
    memset(text, 'x', sizeof(text) - 1);
    CHECK(libcocoa_popup_button_selected_index(popup) == 0);
    SEL at = sel_registerName("itemAtIndex:");
    SEL enabled = sel_registerName("isEnabled");
    id first = ((id (*)(id, SEL, NSInteger))objc_msgSend)((id)popup, at, 0);
    id third = ((id (*)(id, SEL, NSInteger))objc_msgSend)((id)popup, at, 2);
    CHECK(!libcocoa_popup_button_set_item_enabled(NULL, 0, false));
    CHECK(!libcocoa_popup_button_set_item_enabled(popup, 3, false));
    CHECK(libcocoa_popup_button_set_item_enabled(popup, 2, false));
    CHECK(!((BOOL (*)(id, SEL))objc_msgSend)(third, enabled));
    CHECK(((BOOL (*)(id, SEL))objc_msgSend)(first, enabled));
    CHECK(libcocoa_popup_button_selected_index(popup) == 0);
    CHECK(libcocoa_popup_button_set_item_enabled(popup, 2, true));
    CHECK(((BOOL (*)(id, SEL))objc_msgSend)(third, enabled));
    unsigned calls = 0;
    CHECK(libcocoa_popup_button_set_callback(popup, count_action, &calls));
    char new_title[] = "珈琲";
    CHECK(libcocoa_popup_button_set_item_title(popup, 0, new_title));
    memset(new_title, 'x', sizeof(new_title) - 1);
    CHECK(!libcocoa_popup_button_set_item_title(popup, 3, "Bad index"));
    CHECK(!libcocoa_popup_button_set_item_title(popup, 0, "\xff"));
    CHECK(strcmp(libcocoa_popup_button_selected_title(popup), "珈琲") == 0);
    CHECK(libcocoa_popup_button_selected_index(popup) == 0 && calls == 0);
    CHECK(libcocoa_popup_button_set_item_title(popup, 0, "抹茶"));
    CHECK(libcocoa_popup_button_select(popup, 2) && calls == 0);
    CHECK(libcocoa_popup_button_append(popup, "抹茶"));
    CHECK(libcocoa_popup_button_selected_index(popup) == 2 && calls == 0);
    id fourth = ((id (*)(id, SEL, NSInteger))objc_msgSend)((id)popup, at, 3);
    CHECK(fourth && fourth != third);
    id target = ((id (*)(id, SEL))objc_msgSend)((id)popup, sel_registerName("target"));
    SEL get_action = sel_registerName("action");
    SEL action = ((SEL (*)(id, SEL))objc_msgSend)((id)popup, get_action);
    CHECK(target && action);
    ((void (*)(id, SEL, id))objc_msgSend)(target, action, (id)popup);
    CHECK(calls == 1);
    CHECK(libcocoa_popup_button_set_callback(popup, NULL, NULL));
    CHECK(!((SEL (*)(id, SEL))objc_msgSend)((id)popup, get_action));
    CHECK(libcocoa_popup_button_select(popup, 0));
    const char *title = libcocoa_popup_button_selected_title(popup);
    CHECK(title && strcmp(title, "抹茶") == 0);
    CHECK(libcocoa_popup_button_select(popup, 1));
    title = libcocoa_popup_button_selected_title(popup);
    CHECK(title && title[0] == '\0');
    CHECK(libcocoa_popup_button_select(popup, 2));
    CHECK(!libcocoa_popup_button_select(popup, 4));
    CHECK(!libcocoa_popup_button_select(popup, -2));
    CHECK(libcocoa_popup_button_selected_index(popup) == 2);
    title = libcocoa_popup_button_selected_title(popup);
    CHECK(title && strcmp(title, "抹茶") == 0);
    CHECK(libcocoa_popup_button_select(popup, -1));
    CHECK(libcocoa_popup_button_selected_index(popup) == -1);
    CHECK(!libcocoa_popup_button_selected_title(popup));
    CHECK(libcocoa_popup_button_append(popup, "No selection"));
    CHECK(libcocoa_popup_button_remove(popup, 4));
    CHECK(!libcocoa_popup_button_remove(popup, 4));
    CHECK(libcocoa_popup_button_selected_index(popup) == -1);
    CHECK(libcocoa_popup_button_select(popup, 3));
    CHECK(libcocoa_popup_button_remove(popup, 2));
    CHECK(libcocoa_popup_button_selected_index(popup) == 2);
    id (*item_at)(id, SEL, NSInteger) = (id (*)(id, SEL, NSInteger))objc_msgSend;
    CHECK(item_at((id)popup, at, 2) == fourth);
    CHECK(libcocoa_popup_button_remove(popup, 2));
    CHECK(libcocoa_popup_button_selected_index(popup) == 1);
    CHECK(libcocoa_popup_button_remove(popup, 0));
    CHECK(libcocoa_popup_button_selected_index(popup) == 0);
    libcocoa_release(popup);
    const char *choices[] = {"Matcha", "Coffee", "Matcha"};
    libcocoa_ref insertion = libcocoa_popup_button_create(choices, 3);
    CHECK(insertion && libcocoa_popup_button_select(insertion, 2));
    CHECK(!libcocoa_popup_button_insert(insertion, 4, "outside"));
    CHECK(!libcocoa_popup_button_insert(insertion, 1, "\xff"));
    CHECK(libcocoa_popup_button_insert(insertion, 1, "Matcha"));
    CHECK(libcocoa_popup_button_selected_index(insertion) == 3);
    CHECK(libcocoa_popup_button_select(insertion, -1));
    CHECK(libcocoa_popup_button_insert(insertion, 0, "Tea"));
    CHECK(libcocoa_popup_button_selected_index(insertion) == -1);
    libcocoa_release(insertion);
    const char *tip_choices[] = {"Coffee"};
    libcocoa_ref choices_with_tip = libcocoa_popup_button_create(tip_choices, 1);
    id item = ((id (*)(id, SEL, NSInteger))objc_msgSend)((id)choices_with_tip, sel_registerName("itemAtIndex:"), 0);
    id (*get_tip)(id, SEL) = (id (*)(id, SEL))objc_msgSend;
    SEL tip = sel_registerName("toolTip");
    char tip_input[] = "熱いコーヒー";
    CHECK(item && libcocoa_popup_button_set_item_tooltip(choices_with_tip, 0, tip_input));
    tip_input[0] = 'X';
    CHECK(!libcocoa_popup_button_set_item_tooltip(choices_with_tip, 0, "\xff"));
    CHECK(!libcocoa_popup_button_set_item_tooltip(choices_with_tip, 1, NULL));
    CHECK(libcocoa_string_equal((libcocoa_ref)get_tip(item, tip), libcocoa_string_from_utf8("熱いコーヒー")));
    CHECK(libcocoa_popup_button_set_item_tooltip(choices_with_tip, 0, NULL));
    CHECK(!get_tip(item, tip));
    libcocoa_release(choices_with_tip);
    const char *tag_choices[] = {"Matcha", "Matcha"};
    libcocoa_ref tagged = libcocoa_popup_button_create(tag_choices, 2);
    long tag = 99;
    CHECK(tagged && libcocoa_popup_button_set_item_tag(tagged, 1, -7));
    CHECK(!libcocoa_popup_button_set_item_tag(tagged, 2, 5));
    CHECK(libcocoa_popup_button_insert(tagged, 0, "Tea"));
    CHECK(!libcocoa_popup_button_select_tag(tagged, 900));
    CHECK(libcocoa_popup_button_select_tag(tagged, -7));
    CHECK(libcocoa_popup_button_selected_index(tagged) == 2);
    CHECK(libcocoa_popup_button_selected_tag(tagged, &tag) && tag == -7);
    CHECK(libcocoa_popup_button_select(tagged, -1));
    CHECK(!libcocoa_popup_button_selected_tag(tagged, &tag) && tag == -7);
    libcocoa_release(tagged);
    const char *hide_choices[] = {"Matcha", "Coffee"};
    libcocoa_ref hideable = libcocoa_popup_button_create(hide_choices, 2);
    id coffee = ((id (*)(id, SEL, NSInteger))objc_msgSend)((id)hideable, sel_registerName("itemAtIndex:"), 1);
    BOOL (*item_hidden)(id, SEL) = (BOOL (*)(id, SEL))objc_msgSend;
    SEL is_hidden = sel_registerName("isHidden");
    CHECK(coffee && !libcocoa_popup_button_set_item_hidden(hideable, 2, true));
    CHECK(libcocoa_popup_button_set_item_hidden(hideable, 1, true));
    CHECK(item_hidden(coffee, is_hidden) && libcocoa_popup_button_selected_index(hideable) == 0);
    CHECK(libcocoa_popup_button_set_item_hidden(hideable, 1, false) && !item_hidden(coffee, is_hidden));
    libcocoa_release(hideable);
    libcocoa_ref positioned = libcocoa_popup_button_create(NULL, 0);
    NSUInteger (*edge)(id, SEL) = (NSUInteger (*)(id, SEL))objc_msgSend;
    SEL preferred = sel_registerName("preferredEdge");
    CHECK(positioned && libcocoa_popup_button_set_preferred_edge(positioned, LIBCOCOA_POPUP_EDGE_RIGHT));
    CHECK(!libcocoa_popup_button_set_preferred_edge(positioned, (libcocoa_popup_edge)99));
    CHECK(edge((id)positioned, preferred) == CGRectMaxXEdge);
    CHECK(libcocoa_popup_button_set_preferred_edge(positioned, LIBCOCOA_POPUP_EDGE_BOTTOM));
    CHECK(edge((id)positioned, preferred) == CGRectMinYEdge);
    libcocoa_release(positioned);
    libcocoa_pool_drain(pool);
    return EXIT_SUCCESS;
}
