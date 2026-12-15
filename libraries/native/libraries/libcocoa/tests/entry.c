#include <libcocoa/entry.h>
#include <libcocoa/common/types.h>
#include <libcocoa/interface.h>
#include <libcocoa/secure_entry.h>
#include <libcocoa/views.h>
#include <libcocoa/windows.h>

#include <TargetConditionals.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(condition) do { \
    if (!(condition)) { \
        fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #condition); \
        return EXIT_FAILURE; \
    } \
} while (0)

extern id const NSControlTextDidChangeNotification;

typedef struct {
    libcocoa_ref field;
    unsigned calls;
    bool cleared;
} Change;

static void change_once(void *context)
{
    Change *change = context;
    ++change->calls;
    change->cleared = libcocoa_entry_set_change_callback(change->field, NULL, NULL);
}

static void count_action(void *context)
{
    ++*(unsigned *)context;
}

static void post_change(libcocoa_ref field)
{
    id center = ((id (*)(Class, SEL))objc_msgSend)(objc_getClass("NSNotificationCenter"),
        sel_registerName("defaultCenter"));
    ((void (*)(id, SEL, id, id))objc_msgSend)(center, sel_registerName("postNotificationName:object:"),
        NSControlTextDidChangeNotification, (id)field);
}

int main(void)
{
    libcocoa_ref pool = libcocoa_pool_create();
    CHECK(libcocoa_application_initialize());
    libcocoa_ref field = libcocoa_control_entry("Email", 150);
    libcocoa_ref secure = libcocoa_secure_entry_create("Password", 150);
    CHECK(field && secure && !libcocoa_entry_copy_text(NULL) && !libcocoa_entry_copy_text(secure));
    CHECK(!libcocoa_entry_copy_selected_text(NULL) && !libcocoa_entry_copy_selected_text(secure));
    CHECK(!libcocoa_entry_select_all(NULL) && !libcocoa_entry_select_all(secure));
    CHECK(!libcocoa_entry_select_all(field));
    CHECK(!libcocoa_view_set_tooltip(NULL, "Help"));
    CHECK(libcocoa_view_set_accessibility_label(field, "メール欄"));
    CHECK(!libcocoa_view_set_accessibility_label(field, "\xff"));
    id accessible = ((id (*)(id, SEL))objc_msgSend)((id)field, sel_registerName("accessibilityLabel"));
    CHECK(accessible && strcmp(libcocoa_string_utf8((libcocoa_ref)accessible), "メール欄") == 0);
    CHECK(libcocoa_view_set_accessibility_label(field, NULL));
    CHECK(libcocoa_view_set_accessibility_identifier(field, "contact.email"));
    CHECK(!libcocoa_view_set_accessibility_identifier(field, "\xff"));
    SEL identifier = sel_registerName("accessibilityIdentifier");
    id key = ((id (*)(id, SEL))objc_msgSend)((id)field, identifier);
    CHECK(key && strcmp(libcocoa_string_utf8((libcocoa_ref)key), "contact.email") == 0);
    CHECK(libcocoa_view_set_accessibility_identifier(field, NULL));
    CHECK(!((id (*)(id, SEL))objc_msgSend)((id)field, identifier));
    char tip[] = "メール欄";
    CHECK(libcocoa_view_set_tooltip(field, tip));
    memset(tip, 'x', sizeof(tip) - 1);
    CHECK(!libcocoa_view_set_tooltip(field, "\xff"));
    SEL tooltip = sel_registerName("toolTip");
    id text = ((id (*)(id, SEL))objc_msgSend)((id)field, tooltip);
    CHECK(text && strcmp(libcocoa_string_utf8((libcocoa_ref)text), "メール欄") == 0);
    CHECK(libcocoa_view_set_tooltip(field, NULL));
    CHECK(!((id (*)(id, SEL))objc_msgSend)((id)field, tooltip));
    CHECK(!libcocoa_control_set_enabled(NULL, true));
    CHECK(libcocoa_control_set_enabled(field, false));
    BOOL (*enabled)(id, SEL) = (BOOL (*)(id, SEL))objc_msgSend;
    SEL is_enabled = sel_registerName("isEnabled");
    CHECK(!enabled((id)field, is_enabled));
    CHECK(libcocoa_control_set_enabled(field, true) && enabled((id)field, is_enabled));
    SEL editable = sel_registerName("isEditable");
    SEL selectable = sel_registerName("isSelectable");
    CHECK(!libcocoa_entry_set_read_only(secure, true));
    CHECK(libcocoa_entry_set_read_only(field, true));
    CHECK(!enabled((id)field, editable) && enabled((id)field, selectable));
    CHECK(libcocoa_entry_set_read_only(field, false));
    CHECK(enabled((id)field, editable) && enabled((id)field, selectable));
    Change change = {.field = field};
    CHECK(!libcocoa_entry_set_change_callback(secure, change_once, &change));
    CHECK(libcocoa_entry_set_change_callback(field, change_once, &change));
    post_change(secure);
    CHECK(change.calls == 0);
    libcocoa_release(secure);
    CHECK(!libcocoa_entry_set_text(NULL, "Text"));
    CHECK(libcocoa_entry_set_text(field, "日本語 🍐"));
    CHECK(libcocoa_entry_set_alignment(field, LIBCOCOA_ENTRY_ALIGN_CENTER));
    CHECK(!libcocoa_entry_set_alignment(field, (libcocoa_entry_alignment)99));
    const NSInteger native_center = TARGET_ABI_USES_IOS_VALUES ? 1 : 2;
    CHECK(((NSInteger (*)(id, SEL))objc_msgSend)((id)field, sel_registerName("alignment")) == native_center);
    CHECK(!libcocoa_entry_select_range(field, (libcocoa_text_range){0, 3}));
    CHECK(!libcocoa_entry_replace_selection(field, "Inactive"));
    CHECK(!libcocoa_entry_replace_selection(NULL, "Invalid"));
    CHECK(!libcocoa_entry_select_range(field, (libcocoa_text_range){~(size_t)0, 1}));
    libcocoa_ref selection = libcocoa_entry_copy_selected_text(field);
    CHECK(selection && strcmp(libcocoa_string_utf8(selection), "") == 0);
    libcocoa_release(selection);
    CHECK(libcocoa_entry_set_placeholder(field, "新しい例"));
    CHECK(!libcocoa_entry_set_placeholder(field, "\xff"));
    id value = ((id (*)(id, SEL))objc_msgSend)((id)field, sel_registerName("placeholderString"));
    CHECK(strcmp(libcocoa_string_utf8((libcocoa_ref)value), "新しい例") == 0);
    CHECK(libcocoa_entry_set_placeholder(field, NULL));
    CHECK(!((id (*)(id, SEL))objc_msgSend)((id)field, sel_registerName("placeholderString")));
    CHECK(change.calls == 0);
    post_change(field);
    post_change(field);
    CHECK(change.calls == 1 && change.cleared);
    unsigned actions = 0;
    CHECK(!libcocoa_entry_set_submit_callback(NULL, count_action, &actions));
    CHECK(libcocoa_entry_set_submit_callback(field, count_action, &actions));
    id native = (id)field;
    id target = ((id (*)(id, SEL))objc_msgSend)(native, sel_registerName("target"));
    SEL get_action = sel_registerName("action");
    SEL action = ((SEL (*)(id, SEL))objc_msgSend)(native, get_action);
    CHECK(target && action);
    post_change(field);
    CHECK(actions == 0);
    ((void (*)(id, SEL, id))objc_msgSend)(target, action, native);
    CHECK(actions == 1);
    CHECK(libcocoa_entry_set_submit_callback(field, NULL, NULL));
    CHECK(!((SEL (*)(id, SEL))objc_msgSend)(native, get_action));
    CHECK(!libcocoa_entry_set_text(field, "\xff"));
    CHECK(!libcocoa_entry_set_text(field, NULL));
    libcocoa_ref snapshot = libcocoa_entry_copy_text(field);
    CHECK(snapshot);
    CHECK(libcocoa_entry_set_text(field, ""));
    libcocoa_ref empty = libcocoa_entry_copy_text(field);
    CHECK(empty && strcmp(libcocoa_string_utf8(empty), "") == 0);
    libcocoa_release(empty);
    libcocoa_release(field);
    CHECK(strcmp(libcocoa_string_utf8(snapshot), "日本語 🍐") == 0);
    libcocoa_release(snapshot);
    libcocoa_pool_drain(pool);
    return EXIT_SUCCESS;
}
